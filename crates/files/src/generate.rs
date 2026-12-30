use std::sync::Arc;

use cargohold_contracts::{
    Document, DocumentExt, Error, File, FileToSave, Req, Result, SanitizedCollection, Upload, Value,
};
use http::StatusCode;
use tracing::error;

use crate::{
    address::{check_policy, resolve},
    checks::check_with_boxes,
    content::{Content, blocking, is_complete, temp_path},
    data::ExternalFile,
    edits::{
        Edits, Input, Point, Resolved, changes_crop, of_copy, set_focal_point, with_upright_size,
    },
    fetch::download,
    local::{directory, file_at, path_in},
    metadata::remove_metadata,
    names::is_image,
    output::{Built, Output, Storage, built_at_request},
    plan::{Earlier, Outcome, Planner, Rebuild},
    provider::{Downloads, ProviderUpload, RangedSource},
    received::{can_read_by_ranges, waits_for_check},
    run::{Runner, with_transforms},
    serve::{Request, Served},
    source::source_of,
    state::{Checked, changed_keys},
    stored::is_built_on_request,
};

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
    pub downloads: &'a Downloads,
    pub external: Option<ExternalFile>,
    pub is_draft: bool,
    pub overwrite_existing_files: bool,
    pub requires_file: bool,
}

pub struct Generated {
    pub req: Req,
    pub data: Document,
    pub files: Vec<FileToSave>,
    pub is_rename: bool,
}

#[derive(Clone, Copy)]
enum Origin<'a> {
    CopiedOriginal(&'a Document),
    Document,
    External(&'a ExternalFile),
    New,
    Original(&'a Document),
}

impl<'a> Origin<'a> {
    fn original(self) -> Option<&'a Document> {
        match self {
            Self::CopiedOriginal(original) | Self::Original(original) => Some(original),
            _ => None,
        }
    }
}

struct Processed<'a> {
    planner: Planner<'a>,
    resolved: Resolved,
    supplied: bool,
    transforms: Value,
}

impl<'a> Processed<'a> {
    fn new(planner: &Planner<'a>, resolved: Resolved, doc: &Document, supplied: bool) -> Self {
        let mut doc = doc.clone();
        resolved.apply(&mut doc);
        let transforms = doc.get("_transforms").cloned().unwrap_or_default();
        let planner = Planner {
            doc: Arc::new(doc),
            ..planner.clone()
        };
        Self {
            planner,
            resolved,
            supplied,
            transforms,
        }
    }

    fn set(&mut self, values: impl IntoIterator<Item = (&'static str, Value)>) {
        let values = values.into_iter();
        let mut doc = Document::clone(&self.planner.doc);
        doc.extend(values.map(|(name, value)| (name.to_owned(), value)));
        doc.insert("_transforms".into(), self.transforms.clone());
        self.planner.doc = Arc::new(doc);
    }

    fn set_file(&mut self, file: &File) {
        self.set([
            ("filename", file.name.as_str().into()),
            ("filesize", file.size.into()),
            ("mimeType", file.mimetype.as_str().into()),
        ]);
    }

    async fn plan(&self, mime_type: &str, can_store_original: bool) -> Result<Earlier<'a>> {
        let planner = &self.planner;
        let plan = planner.upload(mime_type).await?;
        let is_applied_at_request =
            planner.is_applied_at_request(&plan, &self.transforms, can_store_original);
        Ok(Earlier {
            is_applied_at_request: is_applied_at_request.await?,
            kept_variants: Vec::new(),
            plan,
        })
    }

    fn checked(&self) -> Checked<'_> {
        Checked {
            req: self.planner.req,
            collection: &self.planner.collection.slug,
            doc: with_transforms(&self.planner.doc, &self.transforms),
            original_doc: self.planner.doc.clone(),
        }
    }

    async fn check_supplied(&mut self) -> Result<()> {
        if std::mem::take(&mut self.supplied) {
            self.checked().check_definitions(None).await?;
        }
        Ok(())
    }

    async fn finish(mut self, mut data: Document, input: &Input<'_>) -> Result<Document> {
        self.check_supplied().await?;
        let before = self.planner.doc.get("_transforms");
        let changed = changed_keys(&self.transforms, before.unwrap_or(&Value::Null));
        if !changed.is_empty() {
            self.checked().check_definitions(Some(&changed)).await?;
        }
        let resolved = match self.resolved.waits_for_file {
            true => Input {
                can_wait_for_file: false,
                ..*input
            }
            .resolve()?,
            false => self.resolved,
        };
        resolved.apply(&mut data);
        let point = Point::from_value(self.transforms.get("focalPoint"));
        if let Some(point) = point.filter(|_| input.has_focal_point) {
            set_focal_point(&mut data, point);
        }
        data.insert("_transforms".into(), self.transforms);
        Ok(data)
    }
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
            is_rename: false,
        });
    };
    let is_copy = operation == FileOperation::Duplicate;
    let is_update = operation == FileOperation::Update;
    let incoming = if is_copy { stored } else { &data };
    let given = req.file.as_deref().filter(|_| !is_copy);
    let mut read = None;
    let mut upright = None;
    if is_update
        && given.is_none()
        && args.external.is_none()
        && changes_crop(&req.query, &data, stored)
    {
        (upright, read) = read_turned(req, collection, upload, stored).await;
    }
    let stored = upright.as_ref().unwrap_or(stored);
    let current = if is_update { stored } else { incoming };
    let storage = Storage::of(upload, given);
    let can_store_original = storage.can_store_original;
    let content = given.map(Content::of).transpose()?;
    let input = Input {
        can_wait_for_file: operation == FileOperation::Create && given.is_none(),
        collection: &collection.slug,
        content: content.as_ref(),
        data: &data,
        has_focal_point: upload.focal_point != Some(false),
        req,
        stored: is_update.then_some(stored),
    };
    let resolved = match is_copy {
        true => of_copy(&req.query, &data, stored),
        false => input.resolve()?,
    };
    let mut doc = stored.clone();
    if !is_copy {
        doc.extend(data.clone());
    }
    let planner = Planner {
        collection,
        doc: Arc::default(),
        document_id: is_update.then(|| stored.get("id").cloned()).flatten(),
        req,
    };
    let is_supplied = data.contains_key("_transforms");
    let mut processed = Processed::new(&planner, resolved, &doc, is_supplied);
    let mut edits = processed.resolved.edits;

    let original = current.get("original").and_then(Value::as_object);
    let origin = match (given, &args.external, original) {
        (Some(_), _, _) => Origin::New,
        (None, Some(external), _) => Origin::External(external),
        (None, None, Some(original)) if is_update && retained_original(current).is_some() => {
            Origin::Original(original)
        }
        (None, None, Some(original)) if is_copy && is_built_on_request(current) => {
            Origin::CopiedOriginal(original)
        }
        _ => Origin::Document,
    };
    let retained = match origin {
        Origin::Original(original) => Some(original),
        _ => None,
    };
    let stored_type = retained.unwrap_or(current).text("mimeType");
    let stored_type = stored_type.or(current.text("mimeType")).unwrap_or_default();
    if let Some(original) = origin.original() {
        let get = |name: &str| original.get(name).cloned().unwrap_or_default();
        processed.set([("filesize", get("filesize")), ("mimeType", get("mimeType"))]);
    }

    let fail = |error: Error| to_upload_error(req, error);
    let (outcome, mut earlier) = match origin {
        Origin::New => (Outcome::Keep, None),
        Origin::External(_) => (Outcome::Rebuild, None),
        _ => {
            let rebuild = Rebuild {
                can_apply_at_request: match origin {
                    Origin::Original(_) => true,
                    Origin::CopiedOriginal(_) => can_store_original,
                    _ => false,
                },
                can_keep_variants: retained.is_some(),
                has_crop_edit: Edits::query_changes_size(&req.query),
                has_edit: edits.has_edit(incoming),
                has_focal_point_edit: edits.changes_focal_point(current),
                is_copy,
                mime_type: stored_type,
                previous: is_update.then(|| stored.get("_transforms").unwrap_or(&Value::Null)),
                transforms: &processed.transforms,
                variants: current.get("variants").and_then(Value::as_object),
            };
            let rebuild = processed.planner.rebuild(rebuild);
            rebuild.await.map_err(fail)?
        }
    };
    let finish = |mut data: Document, details: Document| {
        data.extend(details);
        if args.is_draft {
            data.insert("_status".into(), "draft".into());
        }
        data
    };
    if let (Outcome::ApplyAtRequest, Some(original)) = (outcome, retained) {
        let details = built_at_request(original, &processed.transforms);
        let data = finish(incoming.clone(), details);
        return Ok(Generated {
            req: req.clone(),
            data: processed.finish(data, &input).await?,
            files: Vec::new(),
            is_rename: false,
        });
    }

    let mut file = given.cloned();
    let mut overwrites = args.overwrite_existing_files;
    if matches!(outcome, Outcome::Rebuild | Outcome::CopyForRequest) {
        if let Some(original) = origin.original() {
            edits = edits.with_saved(&processed.transforms, original);
        }
        file = match origin {
            Origin::External(external) => Some(read_external(req, upload, external).await?),
            _ if read.is_some() => read,
            origin => {
                let original = origin.original();
                read_saved(req, collection, upload, current, original, stored_type).await?
            }
        };
        if file.is_some() {
            overwrites = !matches!(origin, Origin::External(_));
        }
        if let (Some(file), Some(name)) = (&mut file, current.text("filename"))
            && retained.is_some()
            && !name.is_empty()
        {
            file.name = name.into();
        }
    }
    let overwrites = overwrites && !is_copy;
    let Some(mut file) = file else {
        if args.requires_file {
            return Err(Error::missing_file(&req.i18n));
        }
        return Ok(Generated {
            req: req.clone(),
            data: processed.finish(incoming.clone(), &input).await?,
            files: Vec::new(),
            is_rename: false,
        });
    };

    if !waits_for_check(upload, &file)? {
        file = check_type(collection, file).await?;
    }
    let mut replaced = None;
    if upload.remove_metadata {
        file = remove_metadata(req, file, args.downloads).await?;
        replaced = Some(file.clone()).filter(|file| temp_path(file).is_some());
    }
    if processed.resolved.waits_for_file {
        let content = Content::of(&file)?;
        let input = Input {
            content: Some(&content),
            ..input
        };
        let resolved = input.resolve()?;
        edits = resolved.edits;
        processed = Processed::new(&planner, resolved, &doc, is_supplied);
        earlier = None;
    }
    processed.set_file(&file);
    let mut plan = match earlier.filter(|earlier| earlier.plan.mime_type == file.mimetype) {
        Some(earlier) => earlier,
        None => {
            let plan = processed.plan(&file.mimetype, can_store_original);
            plan.await.map_err(fail)?
        }
    };
    if is_copy
        && !matches!(origin, Origin::CopiedOriginal(_))
        && let Value::Object(transforms) = &mut processed.transforms
    {
        transforms.retain(|key, _| key == "focalPoint" || !plan.plan.claims(key));
        if transforms.is_empty() {
            processed.transforms = Value::Null;
        }
        processed.set([]);
    }

    let mut source = None;
    let provider = ProviderUpload::of(req, collection, &file);
    if let Some(provider) = provider.filter(|_| !is_complete(&file)) {
        let (stages, owners) = plan.work();
        let has_check = waits_for_check(upload, &file)?;
        if stages.is_empty() && (has_check || !owners.is_empty()) && can_read_by_ranges(&file)? {
            source = RangedSource::checked(provider.clone(), upload, &file).await?;
        }
        if source.is_none() && (has_check || !stages.is_empty() || !owners.is_empty()) {
            let probed_type = file.mimetype.clone();
            file = args.downloads.get(&provider).await?.complete(file);
            file = check_type(collection, file).await?;
            replaced = Some(file.clone());
            if file.mimetype != probed_type {
                processed.set_file(&file);
                plan = processed
                    .plan(&file.mimetype, can_store_original)
                    .await
                    .map_err(fail)?;
            }
        }
    }
    processed.check_supplied().await?;

    let Earlier {
        is_applied_at_request,
        ref kept_variants,
        ..
    } = plan;
    let (stages, owners) = plan.work();
    let build = async {
        let has_work = !stages.is_empty() || !owners.is_empty();
        let mut transformed = None;
        if has_work && (source.is_some() || is_complete(&file)) {
            let runner = Runner {
                original: source.unwrap_or_else(|| source_of(&file)),
                planner: &processed.planner,
            };
            let run = runner.run(stages, owners, kept_variants, &mut processed.transforms);
            transformed = Some(run.await?);
        }
        let output = Output {
            current,
            focal_point: edits.focal_point,
            has_focal_point_change: edits.changes_focal_point(current),
            is_applied_at_request,
            is_resetting_crop: retained.is_some_and(|original| edits.resets_crop(original)),
            kept_variants: kept_variants.clone(),
            overwrites,
            planner: processed.planner.clone(),
            prefix: data.text("prefix").map(str::to_owned),
            retained,
            storage,
            transformed,
            transforms: &processed.transforms,
            upload,
            file,
        };
        output.build().await
    };
    let built = build.await.map_err(fail)?;
    let Built {
        data: details,
        file,
        files,
    } = built;
    let data = finish(incoming.clone(), details);
    let mut req = req.clone();
    if let Some(file) = file.or(replaced) {
        req = req.with(|parts| parts.file = Some(Arc::new(file)));
    }
    Ok(Generated {
        req,
        data: processed.finish(data, &input).await?,
        files,
        is_rename: false,
    })
}

fn retained_original(doc: &Document) -> Option<&Document> {
    let original = doc.get("original")?.as_object()?;
    let has = |name: &str| original.text(name).is_some();
    (has("filename") && has("url")).then_some(original)
}

fn to_upload_error(req: &Req, mut error: Error) -> Error {
    if error.name == "ValidationError" || error.status == StatusCode::NOT_IMPLEMENTED {
        return error;
    }
    error!("{error}");
    if error.name == "TransformerContractError" {
        return error;
    }
    let mut wrapped = Error::file_upload(&req.i18n);
    let cause = error.source.take();
    wrapped.source = cause.or_else(|| Some(error.message.as_str().into()));
    wrapped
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

async fn read_saved(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    upload: &Upload,
    doc: &Document,
    original: Option<&Document>,
    mime_type: &str,
) -> Result<Option<File>> {
    if original.is_some() && upload.file_store.is_some() {
        let file = read_remote(req, collection, upload, doc, mime_type).await?;
        return Ok(Some(file));
    }
    read_stored(req, upload, original.unwrap_or(doc), mime_type).await
}

async fn read_turned(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    upload: &Upload,
    stored: &Document,
) -> (Option<Document>, Option<File>) {
    let original = retained_original(stored);
    let mime_type = original.unwrap_or(stored).text("mimeType");
    let mime_type = mime_type.or(stored.text("mimeType")).unwrap_or_default();
    if !matches!(mime_type, "image/jpeg" | "image/png") {
        return (None, None);
    }
    let read = read_saved(req, collection, upload, stored, original, mime_type).await;
    let file = read.ok().flatten();
    let content = file.as_ref().and_then(|file| Content::of(file).ok());
    let upright = content.and_then(|content| with_upright_size(stored, &content));
    (upright, file)
}

async fn read_remote(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    upload: &Upload,
    doc: &Document,
    mime_type: &str,
) -> Result<File> {
    let filename = doc.at("original.filename").and_then(Value::as_str);
    let filename = filename.unwrap_or_default();
    if filename.contains("../") || filename.contains("..\\") {
        return Err(Error::forbidden(&req.i18n));
    }
    let read = async {
        let request = Request {
            filename: filename.into(),
            prefix: None,
            is_original: true,
            collection: collection.clone(),
            req: req.clone(),
        };
        let served = Served {
            is_source: true,
            ..request.served(Some(doc))
        };
        let response = request.respond(upload, served).await?;
        if !response.status().is_success() {
            return Err(Error::internal(format!(
                "Unable to read retained original {filename}"
            )));
        }
        response.into_body().collect(usize::MAX).await
    };
    let data = read.await;
    let data = data.map_err(|cause| Error::file_retrieval(&req.i18n, Some(&cause.message)))?;
    Ok(File {
        name: filename.into(),
        mimetype: mime_type.into(),
        size: data.len() as u64,
        data,
        ..File::default()
    })
}

async fn read_stored(
    req: &Req,
    upload: &Upload,
    doc: &Document,
    mime_type: &str,
) -> Result<Option<File>> {
    let filled = |name: &str| doc.text(name).filter(|text| !text.is_empty());
    let Some((filename, url)) = filled("filename").zip(filled("url")) else {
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
        file.mimetype = mime_type.into();
    }
    Ok(Some(file))
}

async fn check_type(collection: &Arc<SanitizedCollection>, file: File) -> Result<File> {
    let collection = collection.clone();
    blocking(move || check_type_now(&collection, file)).await
}

fn check_type_now(collection: &SanitizedCollection, mut file: File) -> Result<File> {
    if let Some(upload) = collection.upload.get() {
        let content = Content::of(&file)?;
        let is_unchecked_probe = upload.mime_types.is_empty() && !is_complete(&file);
        let are_boxes_valid = is_unchecked_probe.then_some(true);
        let (name, mime_type) = (&file.name, &file.mimetype);
        let detected = check_with_boxes(upload, &content, name, mime_type, are_boxes_valid)?;
        let detected =
            detected.filter(|detected| is_image(&file.mimetype) || is_image(detected.mime_type));
        if let Some(detected) = detected {
            file.mimetype = detected.mime_type.into();
        }
    }
    Ok(file)
}
