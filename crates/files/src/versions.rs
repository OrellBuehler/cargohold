use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    Document, Error, File, FileContent, FileOperations, RemoveVersionFiles, Req, RestoreFiles,
    Result, SanitizedCollection, UploadedFile, Value, document,
};
use http::StatusCode;

use crate::{
    cleanup::{NewFiles, files_of, remove_unless_saved, remove_when_unused, variant_names},
    content::blocking,
    local::{create, directory, path_in},
    received::received_file,
    replace::{archived_name, local_upload, rename, replace_files},
    restore::{AtRequest, check_transforms},
    stored::{StoredFile, entry, stored_files, with_original},
};

const UPLOAD_FIELDS: &[&str] = &[
    "_transforms",
    "_objectKey",
    "_stored",
    "filename",
    "filesize",
    "focalX",
    "focalY",
    "height",
    "mimeType",
    "original",
    "prefix",
    "variants",
    "thumbnailURL",
    "url",
    "width",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Files;

#[async_trait]
impl FileOperations for Files {
    async fn restore_files(&self, req: Req, args: RestoreFiles) -> Result<Document> {
        let RestoreFiles {
            collection,
            id,
            current,
            selected,
        } = args;
        check_transforms(&req, &collection, &selected).await?;
        let at_request = AtRequest::plan(&req, &collection, &id, &selected).await?;
        let api = &req.cms.config.routes.api;
        let current = with_original(api, &collection, current);
        let selected = with_original(api, &collection, selected);
        let mut restored = restored_data(&collection, &current, selected);

        let used = stored_files(api, &collection, &current, false)?;
        let mut files = stored_files(api, &collection, &restored, false)?;
        if !files.is_empty() && local_upload(&collection).is_none() {
            return Err(Error::api(
                "No configured storage adapter can restore this file.",
                StatusCode::BAD_REQUEST,
            ));
        }
        files.retain(|file| used.iter().all(|used| used.key != file.key));
        copy_files(&req, &collection, &mut restored, files).await?;
        replace_files(&req, &collection, &id, &current, &restored, vec![], false).await?;
        if let Some(at_request) = at_request {
            at_request
                .apply(&req, &collection, &id, &mut restored)
                .await?;
        }
        Ok(restored)
    }

    async fn uploaded_file(&self, req: Req, args: UploadedFile) -> Result<File> {
        received_file(&req, &args.collection, args.file).await
    }

    async fn remove_version_files(&self, req: Req, args: RemoveVersionFiles) -> Result<()> {
        let mut files = Vec::new();
        for version in args.versions {
            files.extend(files_of(&req, &args.collection, version)?);
        }
        remove_when_unused(&req, &args.collection, files);
        Ok(())
    }
}

fn restored_data(
    collection: &SanitizedCollection,
    current: &Document,
    mut selected: Document,
) -> Document {
    let mut variants = match selected.shift_remove("variants") {
        Some(Value::Object(variants)) => variants,
        _ => Document::new(),
    };
    let configured = variant_names(collection);
    variants.retain(|name, variant| {
        configured.contains(&name.as_str()) && variant.as_object().is_some()
    });
    let before = current.get("variants").and_then(Value::as_object);
    for name in before.into_iter().flat_map(Document::keys) {
        if !variants.contains_key(name) {
            variants.insert(name.clone(), empty_variant().into());
        }
    }
    selected.insert("variants".into(), variants.into());

    let fields = &collection.flattened_fields;
    fields
        .iter()
        .filter_map(|field| field.name.as_deref())
        .filter(|name| UPLOAD_FIELDS.contains(name))
        .map(|name| {
            let value = selected.shift_remove(name).unwrap_or_default();
            (name.into(), value)
        })
        .collect()
}

fn empty_variant() -> Document {
    document! {
        "_objectKey": null, "_stored": null, "filename": null, "filesize": null, "height": null,
        "mimeType": null, "prefix": null, "url": null, "width": null,
    }
}

async fn copy_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    restored: &mut Document,
    files: Vec<StoredFile>,
) -> Result<()> {
    let Some(upload) = local_upload(collection).filter(|_| !files.is_empty()) else {
        return Ok(());
    };
    let directory = directory(upload)?;
    let keys: Vec<String> = files.iter().map(|file| file.key.clone()).collect();
    let (copies, names) = blocking(move || {
        let mut copies = NewFiles {
            directory,
            keys: Vec::new(),
            are_kept: false,
        };
        let mut names = HashMap::new();
        for key in keys {
            let id = format!("{:016x}{:016x}", getrandom::u64()?, getrandom::u64()?);
            let name = archived_name(&key, &id.into(), 0);
            let source = FileContent::Path(path_in(&copies.directory, &key)?);
            create(&copies.directory, &name, &source)?;
            copies.keys.push(name.clone());
            names.insert(key, name);
        }
        Ok((copies, names))
    })
    .await?;
    remove_unless_saved(req, collection, copies);
    for file in files {
        for role in &file.roles {
            if let Some(entry) = entry(restored, role) {
                rename(entry, &file.key, &names[&file.key]);
            }
        }
    }
    Ok(())
}
