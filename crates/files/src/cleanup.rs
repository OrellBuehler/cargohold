use std::{collections::BTreeSet, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Error, FileLocation, FileRole, Id, Outcome, Req, Result,
    SanitizedCollection, Select, Value, Where,
    db::{DbContext, Find},
    field, json,
};
use tracing::error;

use crate::{
    content::blocking,
    local::{directory, remove},
    store::{NewFiles, Store},
    stored::{StoredFile, api_path, is_managed, stored_doc, stored_files, with_original},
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

pub(crate) fn remove_unless_saved(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    files: NewFiles,
) {
    if req.transaction.is_none() {
        files.keep();
        return;
    }
    let collection = collection.clone();
    let after = after_request(req);
    req.after_transaction(move |outcome| async move {
        match outcome {
            Outcome::Saved => {
                files.keep();
            }
            Outcome::RolledBack => remove_now(files).await,
            Outcome::Unknown => remove_unreferenced(&after, &collection, files).await,
        }
    });
}

async fn remove_now(files: NewFiles) {
    let store = files.store.clone();
    store.remove_all(&files.keep()).await;
}

pub(crate) async fn remove_unreferenced(
    req: &Req,
    collection: &SanitizedCollection,
    files: NewFiles,
) {
    let store = files.store.clone();
    let stored = files.keep().into_iter().map(|key| StoredFile {
        key,
        roles: Vec::new(),
    });
    match unreferenced(req, collection, stored.collect()).await {
        Ok(keys) => store.remove_all(&keys).await,
        Err(cause) => error!("Failed to look for documents of new files: {cause}"),
    }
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
            if let Some(store) = Store::of(&after, &collection)? {
                store.remove_all(&keys).await;
            }
            Ok::<_, Error>(())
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

fn endings(key: &str) -> impl Iterator<Item = &str> {
    let slashes = key.match_indices('/').map(|(index, _)| index + 1);
    std::iter::once(0).chain(slashes).map(|start| &key[start..])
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
    let names: BTreeSet<&str> = left.iter().flat_map(|key| endings(key)).collect();
    let names: Vec<_> = names.into_iter().map(Value::from).collect();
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
                    for file in files_of(req, collection, doc).await? {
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

pub(crate) async fn files_of(
    req: &Req,
    collection: &SanitizedCollection,
    doc: Document,
) -> Result<Vec<StoredFile>> {
    let doc = stored_doc(req, collection, doc).await?;
    stored_files(&api_path(&req.cms.config), collection, &doc, false)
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
                files.extend(files_of(req, collection, doc).await?);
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
    let mut files = files_of(req, collection, doc.clone()).await?;
    if files.is_empty() && !collection.versions.is_enabled() {
        files = unmanaged_files(collection, doc)?;
    }
    if collection.versions.is_enabled() {
        files.extend(files_of_versions(req, collection, id).await?);
    }
    remove_when_unused(req, collection, files);
    delete_unmanaged(req, collection, doc).await
}

fn names_in(doc: &Document) -> impl Iterator<Item = &str> {
    let variants = doc.get("variants").and_then(Value::as_object);
    let variants = variants.into_iter().flat_map(Document::values);
    let variants = variants.map(|variant| variant.get("filename")?.as_str());
    let names = [doc.text("filename")].into_iter().chain(variants).flatten();
    names.filter(|name| !name.is_empty())
}

pub(crate) fn unmanaged_files(
    collection: &SanitizedCollection,
    doc: &Document,
) -> Result<Vec<StoredFile>> {
    let upload = collection.upload.get();
    let store = upload.and_then(|upload| upload.file_store.as_ref());
    let Some(store) = store.filter(|_| !is_managed(doc)) else {
        return Ok(Vec::new());
    };
    let keys = names_in(doc).map(|filename| {
        let location = FileLocation {
            object_key: doc.text("_objectKey"),
            filename,
            prefix: doc.text("prefix"),
        };
        Ok(StoredFile {
            key: store.key(location)?,
            roles: Vec::new(),
        })
    });
    keys.collect()
}

pub(crate) async fn delete_unmanaged(
    req: &Req,
    collection: &SanitizedCollection,
    doc: &Document,
) -> Result<()> {
    let stored = with_original(&api_path(&req.cms.config), collection, doc.clone());
    let has_original = stored.get("original").is_some_and(|value| !value.is_null());
    let Some(upload) = collection.upload.get() else {
        return Ok(());
    };
    if collection.versions.is_enabled()
        || has_original
        || upload.static_dir.is_none()
        || upload.file_store.is_some()
    {
        return Ok(());
    }
    let names: Vec<_> = names_in(doc).map(str::to_owned).collect();
    let directory = directory(upload)?;
    let removed = blocking(move || names.iter().try_for_each(|name| remove(&directory, name)));
    removed.await.map_err(|cause| {
        error!("{cause}");
        Error::deleting_file(&req.i18n)
    })
}
