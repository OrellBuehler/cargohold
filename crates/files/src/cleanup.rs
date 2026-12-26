use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Error, FileRole, Id, Outcome, Req, Result, SanitizedCollection, Select,
    Value, Where,
    db::{DbContext, Find},
    field, json,
};
use tracing::error;

use crate::{
    content::blocking,
    local::{directory, remove},
    stored::{StoredFile, stored_files, with_original},
};

const PAGE: usize = 100;

pub(crate) fn db_context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

pub(crate) fn after_request(req: &Req) -> Req {
    req.with(|parts| {
        parts.transaction = None;
        parts.follow_ups = Default::default();
    })
}

pub(crate) struct NewFiles {
    pub directory: PathBuf,
    pub keys: Vec<String>,
    pub are_kept: bool,
}

impl NewFiles {
    fn keep(&mut self) {
        self.are_kept = true;
    }

    fn remove_only(&mut self, keys: Vec<String>) {
        self.keys = keys;
        self.are_kept = false;
    }
}

impl Drop for NewFiles {
    fn drop(&mut self) {
        if self.are_kept {
            return;
        }
        for key in &self.keys {
            if let Err(cause) = remove(&self.directory, key) {
                error!("Failed to remove the new file {key}: {cause}");
            }
        }
    }
}

pub(crate) fn remove_unless_saved(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    mut files: NewFiles,
) {
    if req.transaction.is_none() {
        files.keep();
    }
    let collection = collection.clone();
    let after = after_request(req);
    req.after_transaction(move |outcome| async move {
        match outcome {
            Outcome::Saved => files.keep(),
            Outcome::RolledBack => {}
            Outcome::Unknown => {
                let stored = files.keys.iter().map(|key| StoredFile {
                    key: key.clone(),
                    roles: Vec::new(),
                });
                match unreferenced(&after, &collection, stored.collect()).await {
                    Ok(unreferenced) => {
                        files.remove_only(unreferenced);
                    }
                    Err(cause) => {
                        files.keep();
                        error!("Failed to look for documents of new files: {cause}");
                    }
                }
            }
        }
    });
}

pub(crate) fn remove_when_unused(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    files: Vec<StoredFile>,
) {
    if files.is_empty() {
        return;
    }
    let collection = collection.clone();
    let after = after_request(req);
    req.after_transaction(move |outcome| async move {
        if outcome == Outcome::RolledBack {
            return;
        }
        let removed = async {
            let keys = unreferenced(&after, &collection, files).await?;
            let directory = collection.upload.get().map(directory).transpose()?;
            blocking(move || {
                for key in directory.iter().flat_map(|_| &keys) {
                    if let Err(cause) = directory.iter().try_for_each(|path| remove(path, key)) {
                        error!("Failed to delete the unused file {key}: {cause}");
                    }
                }
                Ok(())
            })
            .await
        };
        if let Err(cause) = removed.await {
            error!("Failed to delete unused files: {cause}");
        }
    });
}

pub(crate) fn variant_names(collection: &SanitizedCollection) -> Vec<&str> {
    let is_named = |field: &cargohold_contracts::FlattenedField, name: &str| {
        field.name.as_deref() == Some(name)
    };
    let fields = &collection.flattened_fields;
    let variants = fields.iter().find(|field| is_named(field, "variants"));
    let variants = variants.map_or(&[][..], |field| &field.fields);
    variants
        .iter()
        .filter(|field| field.fields.iter().any(|field| is_named(field, "filename")))
        .filter_map(|field| field.name.as_deref())
        .collect()
}

async fn unreferenced(
    req: &Req,
    collection: &SanitizedCollection,
    files: Vec<StoredFile>,
) -> Result<Vec<String>> {
    let variants = variant_names(collection);
    let is_known = |role: &FileRole| match role {
        FileRole::Variant(name) => variants.contains(&name.as_str()),
        _ => true,
    };
    let mut left: BTreeSet<String> = files
        .into_iter()
        .filter(|file| file.roles.iter().all(is_known))
        .map(|file| file.key)
        .collect();
    let names: Vec<Value> = left.iter().cloned().map(Value::from).collect();
    let mut paths = vec!["filename".to_owned(), "original.filename".into()];
    paths.extend(
        variants
            .iter()
            .map(|name| format!("variants.{name}.filename")),
    );

    let entry = json!({ "_objectKey": true, "filename": true, "prefix": true, "url": true });
    let mut select = json!({
        "_objectKey": true, "filename": true, "prefix": true, "url": true,
        "filesize": true, "mimeType": true, "original": entry,
    });
    if !variants.is_empty() {
        let variants = variants.iter().map(|name| (*name, entry.clone()));
        select["variants"] = variants.collect();
    }

    for names in names.chunks(PAGE) {
        for in_versions in [false, true] {
            if in_versions && !collection.versions.is_enabled() {
                continue;
            }
            let filter = Where::any_of(paths.iter().map(|path| {
                let prefix = if in_versions { "version." } else { "" };
                field(format!("{prefix}{path}")).is_in(names.to_vec())
            }));
            let select: Select = serde_json::from_value(match in_versions {
                true => json!({ "version": select }),
                false => select.clone(),
            })?;
            let mut page = 1;
            while !left.is_empty() {
                let find = Find {
                    limit: Some(PAGE as i64),
                    page: Some(page),
                    select: Some(select.clone()),
                    ..Find::new(collection.slug.as_str())
                };
                let find = find.filter(filter.clone()).sort(["id"]);
                let db = &req.cms.db;
                let found = match in_versions {
                    true => db.find_versions(&db_context(req), find).await?,
                    false => db.find(&db_context(req), find).await?,
                };
                let count = found.docs.len();
                for mut doc in found.docs {
                    if in_versions {
                        let Some(Value::Object(version)) = doc.shift_remove("version") else {
                            continue;
                        };
                        doc = version;
                    }
                    for file in files_of(req, collection, doc)? {
                        left.remove(&file.key);
                    }
                }
                if count < PAGE {
                    break;
                }
                page += 1;
            }
        }
    }
    Ok(left.into_iter().collect())
}

pub(crate) fn files_of(
    req: &Req,
    collection: &SanitizedCollection,
    doc: Document,
) -> Result<Vec<StoredFile>> {
    let api = &req.cms.config.routes.api;
    let doc = with_original(api, collection, doc);
    stored_files(api, collection, &doc, false)
}

async fn files_of_versions(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
) -> Result<Vec<StoredFile>> {
    let mut files = Vec::new();
    let mut page = 1;
    loop {
        let find = Find::new(collection.slug.as_str())
            .filter(field("parent").equals(id.clone()))
            .limit(PAGE as i64)
            .page(page);
        let found = req.cms.db.find_versions(&db_context(req), find).await?;
        let count = found.docs.len();
        for mut version in found.docs {
            if let Some(Value::Object(doc)) = version.shift_remove("version") {
                files.extend(files_of(req, collection, doc)?);
            }
        }
        if count < PAGE {
            return Ok(files);
        }
        page += 1;
    }
}

pub async fn delete_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    doc: &Document,
) -> Result<()> {
    if !collection.upload.is_enabled() {
        return Ok(());
    }
    let mut files = files_of(req, collection, doc.clone())?;
    if collection.versions.is_enabled() {
        files.extend(files_of_versions(req, collection, id).await?);
    }
    remove_when_unused(req, collection, files);
    delete_unmanaged(req, collection, doc).await
}

pub(crate) async fn delete_unmanaged(
    req: &Req,
    collection: &SanitizedCollection,
    doc: &Document,
) -> Result<()> {
    let stored = with_original(&req.cms.config.routes.api, collection, doc.clone());
    let has_original = stored.get("original").is_some_and(|value| !value.is_null());
    let Some(upload) = collection.upload.get() else {
        return Ok(());
    };
    if collection.versions.is_enabled() || has_original || upload.static_dir.is_none() {
        return Ok(());
    }
    let variants = doc.get("variants").and_then(Value::as_object);
    let variants = variants.into_iter().flat_map(Document::values);
    let names: Vec<String> = [doc.text("filename")]
        .into_iter()
        .chain(variants.map(|variant| variant.get("filename")?.as_str()))
        .flatten()
        .filter(|name| !name.is_empty())
        .map(Into::into)
        .collect();
    let directory = directory(upload)?;
    let removed = blocking(move || names.iter().try_for_each(|name| remove(&directory, name)));
    removed.await.map_err(|cause| {
        error!("{cause}");
        Error::deleting_file(&req.i18n)
    })
}
