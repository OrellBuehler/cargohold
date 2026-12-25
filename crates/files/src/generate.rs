use std::{path::Path, sync::Arc};

use bytes::Bytes;
use cargohold_contracts::{
    Document, DocumentExt, Error, File, Req, Result, SanitizedCollection, Upload, Value, db,
    document, field,
};
use tracing::error;

use crate::{
    address::{check_policy, resolve},
    checks::check,
    cleanup::db_context,
    content::{Content, blocking, is_complete, temp_path},
    data::ExternalFile,
    edits::{Current, Edits},
    fetch::download,
    local::{Source, directory, file_at, path_in},
    names::{extension, is_image, next_name, safe_name},
    probe::{Dimensions, dimensions},
    serve::with_filename,
    stored::{file_url, is_built_on_request},
};

#[derive(Clone, Debug)]
pub struct FileToSave {
    pub(crate) name: String,
    pub(crate) source: Source,
}

impl FileToSave {
    pub fn new(name: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            name: name.into(),
            source: Source::Bytes(data.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOperation {
    Create,
    Duplicate,
    Update,
}

pub struct Generate<'a> {
    pub req: &'a Req,
    pub collection: &'a Arc<SanitizedCollection>,
    pub operation: FileOperation,
    pub data: Document,
    pub stored: &'a Document,
    pub external: Option<ExternalFile>,
    pub is_draft: bool,
    pub overwrite_existing_files: bool,
    pub requires_file: bool,
}

pub struct Generated {
    pub req: Req,
    pub data: Document,
    pub files: Vec<FileToSave>,
}

pub async fn generate(args: Generate<'_>) -> Result<Generated> {
    let Generate {
        req,
        collection,
        operation,
        data,
        stored,
        ..
    } = args;
    let Some(upload) = collection.upload.get() else {
        return Ok(Generated {
            req: req.clone(),
            data,
            files: Vec::new(),
        });
    };
    let is_copy = operation == FileOperation::Duplicate;
    let given = req.file.as_deref().filter(|_| !is_copy);
    let has_focal_point = upload.focal_point != Some(false);
    let edits = if is_copy {
        Edits::of_copy(has_focal_point, &data, stored)
    } else {
        let is_create = operation == FileOperation::Create;
        let current = Current {
            data: &data,
            stored: (!is_create).then_some(stored),
            has_new_file: given.is_some(),
            is_create,
        };
        Edits::new(&req.query, has_focal_point, &current)?
    };
    let prefix = data.text("prefix").map(str::to_owned);
    let mut data = if is_copy { stored.clone() } else { data };

    let is_kept = !is_copy
        && (operation == FileOperation::Update
            || data.text("mimeType").is_some()
            || !edits.changes_focal_point(&data));
    let is_external = args.external.is_some();
    let read = match (given, args.external) {
        (Some(_), _) => None,
        (None, Some(file)) => Some(read_external(req, upload, &file).await?),
        (None, None) if is_kept => None,
        (None, None) => read_stored(req, upload, &data).await?,
    };
    let overwrites = match &read {
        Some(_) => !is_copy && !is_external,
        None => args.overwrite_existing_files,
    };
    let Some(file) = read.or_else(|| given.cloned()) else {
        if args.requires_file {
            return Err(Error::missing_file(&req.i18n));
        }
        edits.apply(&mut data, None);
        return Ok(Generated {
            req: req.clone(),
            data,
            files: Vec::new(),
        });
    };
    let reference = file.upload_reference.as_ref();
    if reference.is_some_and(|reference| !reference.is_null()) {
        return Err(Error::not_implemented("files sent straight to storage"));
    }

    if !req.cms.config.upload.transformers.is_empty() {
        return Err(Error::not_implemented("upload transformers"));
    }

    let checked = collection.clone();
    let (file, size) = blocking(move || inspect(&checked, file)).await?;
    let fail = |cause: Error| {
        error!("{cause}");
        Error::file_upload(&req.i18n)
    };
    let mut name = safe_name(&file.name, None).map_err(fail)?;
    let mut mime_type = file.mimetype.clone();
    if mime_type == "application/xml" && extension(&name) == "svg" {
        mime_type = "image/svg+xml".into();
    }
    if !overwrites || !upload.disable_local_storage {
        name = free_name(req, collection, upload, name, prefix.as_deref())
            .await
            .map_err(fail)?;
    }

    edits.apply(&mut data, Some(&file.mimetype));
    data.insert("filename".into(), name.clone().into());
    data.insert("filesize".into(), file.size.into());
    data.insert("mimeType".into(), mime_type.into());
    let old = if operation == FileOperation::Update {
        stored
    } else {
        &data
    };
    let was_built_on_request = is_built_on_request(old);
    let old_prefix = old.get("prefix").cloned();
    let sides = size.map(|Dimensions { width, height }| [("width", width), ("height", height)]);
    let sides = sides.into_iter().flatten();
    data.extend(sides.clone().map(|(side, size)| (side.into(), size.into())));
    if !upload.disable_local_storage {
        let url = file_url(&req.cms.config.routes.api, &collection.slug, &name, false);
        let mut original = document! {
            "filename": name, "filesize": file.size, "mimeType": file.mimetype, "url": url,
        };
        original.extend(old_prefix.map(|prefix| ("prefix".into(), prefix)));
        original.extend(sides.map(|(side, size)| (side.into(), size.into())));
        data.insert("original".into(), original.into());
    }
    if was_built_on_request {
        data.insert("_stored".into(), Value::Null);
    }
    if args.is_draft {
        data.insert("_status".into(), "draft".into());
    }

    let mut files = Vec::new();
    let mut req = req.clone();
    if let Some(path) = temp_path(&file) {
        if !upload.disable_local_storage {
            let source = Source::Path(path.into());
            files.push(FileToSave { name, source });
        }
    } else if is_complete(&file) {
        let source = Source::Bytes(file.data.clone());
        files.push(FileToSave { name, source });
        req = req.with(|parts| parts.file = Some(Arc::new(file)));
    }
    Ok(Generated { req, data, files })
}

async fn read_external(req: &Req, upload: &Upload, file: &ExternalFile) -> Result<File> {
    if file.filename.contains("../") || file.filename.contains("..\\") {
        return Err(Error::forbidden(&req.i18n));
    }
    let found = resolve(req, &file.url)?;
    check_policy(upload, found.url.as_str(), false)?;
    let file = download(req, upload, file).await;
    file.map_err(|cause| Error::file_retrieval(&req.i18n, Some(&cause.message)))
}

async fn read_stored(req: &Req, upload: &Upload, doc: &Document) -> Result<Option<File>> {
    let Some(filename) = doc.text("filename").filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let Some(url) = doc.text("url").filter(|url| !url.is_empty()) else {
        return Ok(None);
    };
    if filename.contains("../") || filename.contains("..\\") {
        return Err(Error::forbidden(&req.i18n));
    }
    let server_url = &req.cms.config.server_url;
    let is_local = url.starts_with('/') || !server_url.is_empty() && url.starts_with(server_url);
    let file = if is_local && !upload.disable_local_storage {
        file_at(path_in(&directory(upload)?, filename)?).await
    } else {
        let file = ExternalFile {
            filename: filename.into(),
            url: url.into(),
        };
        download(req, upload, &file).await
    };
    let mut file = file.map_err(|cause| Error::file_retrieval(&req.i18n, Some(&cause.message)))?;
    if file.mimetype.is_empty() {
        file.mimetype = doc.text("mimeType").unwrap_or_default().into();
    }
    Ok(Some(file))
}

fn inspect(collection: &SanitizedCollection, mut file: File) -> Result<(File, Option<Dimensions>)> {
    let content = Content::of(&file)?;
    if let Some(upload) = collection.upload.get() {
        let detected = check(upload, &content, &file.name, &file.mimetype)?;
        let detected =
            detected.filter(|detected| is_image(&file.mimetype) || is_image(detected.mime_type));
        if let Some(detected) = detected {
            file.mimetype = detected.mime_type.into();
        }
    }
    let size = is_image(&file.mimetype).then(|| dimensions(&content).ok()?);
    Ok((file, size.flatten()))
}

async fn free_name(
    req: &Req,
    collection: &SanitizedCollection,
    upload: &Upload,
    mut name: String,
    prefix: Option<&str>,
) -> Result<String> {
    let has_prefix = |field: &cargohold_contracts::Field| field.name.as_deref() == Some("prefix");
    let prefix = prefix.filter(|_| collection.fields.iter().any(has_prefix));
    let directory = directory(upload)?;
    loop {
        let mut filter = with_filename(collection, &name);
        if let Some(prefix) = prefix {
            filter = filter.and(field("prefix").equals(prefix));
        }
        let find = db::FindOne {
            filter,
            ..db::FindOne::new(collection.slug.as_str())
        };
        let is_taken = req.cms.db.find_one(&db_context(req), find).await?.is_some()
            || exists(&directory, &name).await?;
        if !is_taken {
            return Ok(name);
        }
        name = next_name(&name);
    }
}

async fn exists(directory: &Path, name: &str) -> Result<bool> {
    let path = path_in(directory, name)?;
    Ok(tokio::fs::try_exists(path).await?)
}
