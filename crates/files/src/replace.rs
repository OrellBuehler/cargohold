use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use cargohold_contracts::{
    Document, DocumentExt, FileRole, FileToSave, Id, Req, Result, SanitizedCollection, Upload,
    Value,
    db::{Find, UpdateVersion},
    field,
};
use cargohold_hooks::reject_write_in_validation;
use cargohold_versions::{SaveVersion, save_version};

use crate::{
    cleanup::{
        db_context, delete_unmanaged, remove_unless_saved, remove_unreferenced, remove_when_unused,
        unmanaged_files,
    },
    content::blocking,
    generate::Generated,
    local::create,
    names::encode,
    received::provider_reference,
    store::{NewFiles, Store, is_taken},
    stored::{StoredFile, api_path, entry, is_managed, stored_doc, stored_files, with_original},
};

pub struct StoredFiles {
    collection: Arc<SanitizedCollection>,
    files: Option<NewFiles>,
    req: Req,
}

impl StoredFiles {
    pub fn keep(self) -> Option<Managed> {
        let files = self.files?;
        let is_remote = matches!(files.store, Store::Remote { .. });
        let managed = is_remote.then(|| Managed::new(&self.req, files.has_metadata));
        remove_unless_saved(&self.req, &self.collection, files);
        managed
    }
}

pub(crate) const MANAGED: &str = "_payloadManagedCloudStorage";

pub struct Managed {
    has_metadata: bool,
    previous: Option<Value>,
    req: Req,
}

impl Managed {
    fn new(req: &Req, has_metadata: bool) -> Self {
        let previous = req.context.get(MANAGED);
        req.context.set(MANAGED, true);
        Self {
            has_metadata,
            previous,
            req: req.clone(),
        }
    }

    pub fn depth(&self) -> Option<i64> {
        self.has_metadata.then_some(0)
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(previous) => self.req.context.set(MANAGED, previous),
            None => drop(self.req.context.remove(MANAGED)),
        }
    }
}

pub async fn store_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    doc: &mut Document,
    files: Vec<FileToSave>,
) -> Result<StoredFiles> {
    reject_write_in_validation(req)?;
    Ok(StoredFiles {
        collection: collection.clone(),
        files: stage(req, collection, doc, files).await?,
        req: req.clone(),
    })
}

async fn stage(
    req: &Req,
    collection: &SanitizedCollection,
    doc: &mut Document,
    files: Vec<FileToSave>,
) -> Result<Option<NewFiles>> {
    let original = req.file.as_ref();
    let original = original.and_then(|file| file.provider_original.as_ref());
    let upload = collection.upload.get();
    let is_remote = upload.is_some_and(|upload| upload.file_store.is_some());
    let original = original.filter(|_| is_remote);
    if files.is_empty() && original.is_none() {
        return Ok(None);
    }
    let Some(store) = Store::of(req, collection)? else {
        return Ok(None);
    };
    let mut new = NewFiles::new(store.clone());
    match store {
        Store::Local(directory) => {
            let store = move || {
                std::fs::create_dir_all(&directory)?;
                for file in files {
                    create(&directory, &file.filename, &file.content)?;
                    new.keys.push(file.filename);
                }
                Ok(new)
            };
            blocking(store).await.map(Some)
        }
        Store::Remote { files: store, .. } => {
            if let Some(original) = original {
                let api = &api_path(&req.cms.config);
                let stored = stored_files(api, collection, doc, true)?;
                let is_original = |file: &&StoredFile| {
                    file.key == original.key && file.roles.contains(&FileRole::Original)
                };
                let stored = stored.iter().find(is_original);
                new.keys.extend(stored.map(|file| file.key.clone()));
            }
            let metadata = store.stage(req, doc, files, &mut new.keys).await?;
            new.has_metadata = !metadata.is_empty();
            doc.extend(metadata);
            Ok(Some(new))
        }
    }
}

pub struct FileChange {
    collection: Arc<SanitizedCollection>,
    managed: Managed,
    new: Option<NewFiles>,
    old: Vec<StoredFile>,
    req: Req,
}

impl FileChange {
    pub fn depth(&self) -> Option<i64> {
        self.managed.depth()
    }

    pub async fn finish<T>(self, result: Result<T>) -> Result<T> {
        let Self {
            collection,
            managed: _managed,
            new,
            old,
            req,
        } = self;
        match (&result, new) {
            (Ok(_), new) => {
                if let Some(new) = new {
                    remove_unless_saved(&req, &collection, new);
                }
                remove_when_unused(&req, &collection, old);
            }
            (Err(_), Some(new)) if req.transaction.is_none() => {
                remove_unreferenced(&req, &collection, new).await;
            }
            (Err(_), _) => {}
        }
        result
    }
}

pub async fn change_files(
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    before: &Document,
    current: &Document,
    generated: &mut Generated,
) -> Result<Option<FileChange>> {
    let Generated {
        data, files, req, ..
    } = generated;
    let upload = collection.upload.get();
    if upload.is_none_or(|upload| upload.file_store.is_none()) {
        return Ok(None);
    }
    let api = &api_path(&req.cms.config);
    let keys = |files: &[StoredFile]| -> BTreeSet<String> {
        files.iter().map(|file| file.key.clone()).collect()
    };
    let mut old = stored_files(api, collection, current, false)?;
    let mut next = current.clone();
    next.extend(data.clone());
    let kept = keys(&stored_files(api, collection, &next, true)?);
    let file = req.file.as_deref();
    let is_direct = file
        .is_some_and(|file| provider_reference(file).is_some() && file.provider_original.is_none());
    let is_from_provider = file.is_some_and(|file| file.provider_original.is_some());
    if files.is_empty() && !is_from_provider && !is_direct && kept == keys(&old) {
        return Ok(None);
    }
    reject_write_in_validation(req)?;
    if is_direct && !collection.versions.is_enabled() {
        old.extend(unmanaged_files(collection, current)?);
    }
    let new = stage(req, collection, data, std::mem::take(files)).await?;
    if collection.versions.is_enabled() && !is_managed(before) && is_managed(current) {
        describe_versions(req, collection, id, current).await?;
    }
    let has_metadata = new.as_ref().is_some_and(|new| new.has_metadata);
    Ok(Some(FileChange {
        collection: collection.clone(),
        managed: Managed::new(req, has_metadata),
        new,
        old,
        req: req.clone(),
    }))
}

async fn describe_versions(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    current: &Document,
) -> Result<()> {
    let versions = versions_of(req, collection, id).await?;
    if versions.is_empty() {
        let version = SaveVersion::new(id.clone(), current.clone());
        return save_version(req, collection, version).await.map(drop);
    }
    for mut row in versions {
        let Some(Value::Object(version)) = row.shift_remove("version") else {
            continue;
        };
        if is_managed(&version) {
            continue;
        }
        let version = stored_doc(req, collection, version).await?;
        if is_managed(&version) {
            update_version(req, collection, &row, version).await?;
        }
    }
    Ok(())
}

async fn update_version(
    req: &Req,
    collection: &SanitizedCollection,
    row: &Document,
    version: Document,
) -> Result<()> {
    let names = [
        "createdAt",
        "latest",
        "parent",
        "publishedLocale",
        "updatedAt",
    ];
    let kept = names.map(|name| Some((name.into(), row.get(name)?.clone())));
    let mut data: Document = kept.into_iter().flatten().collect();
    data.insert("version".into(), version.into());
    let update = UpdateVersion {
        id: row.id(),
        ..UpdateVersion::new(collection.slug.as_str(), data)
    };
    req.cms.db.update_version(&db_context(req), update).await?;
    Ok(())
}

pub(crate) fn local_upload(collection: &SanitizedCollection) -> Option<&Upload> {
    let upload = collection.upload.get();
    upload.filter(|upload| !upload.disable_local_storage && upload.file_store.is_none())
}

pub async fn replace_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    current: &Document,
    next: &Document,
    files: Vec<FileToSave>,
    is_current_published: bool,
) -> Result<()> {
    let has_original = next.get("original").is_some_and(|value| !value.is_null());
    let is_managed = has_original && local_upload(collection).is_some();
    if !files.is_empty() && !is_managed && !is_current_published {
        delete_unmanaged(req, collection, current).await?;
    }
    if local_upload(collection).is_none() {
        return Ok(());
    }
    let api = &api_path(&req.cms.config);
    let current = with_original(api, collection, current.clone());
    let mut merged = current.clone();
    merged.extend(next.clone());
    let kept = stored_files(api, collection, &merged, true)?;
    let mut outgoing = stored_files(api, collection, &current, false)?;
    outgoing.retain(|file| kept.iter().all(|kept| kept.key != file.key));

    let mut next = next.clone();
    store_files(req, collection, &mut next, files).await?.keep();
    if !outgoing.is_empty() && collection.versions.is_enabled() {
        keep_in_versions(req, collection, id, current, &outgoing).await?;
    }
    remove_when_unused(req, collection, outgoing);
    Ok(())
}

pub(crate) async fn versions_of(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
) -> Result<Vec<Document>> {
    let find = Find::new(collection.slug.as_str())
        .filter(field("parent").equals(id.clone()))
        .limit(0)
        .pagination(false)
        .sort(["-updatedAt"]);
    let found = req.cms.db.find_versions(&db_context(req), find).await?;
    Ok(found.docs)
}

async fn keep_in_versions(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    current: Document,
    outgoing: &[StoredFile],
) -> Result<()> {
    let api = &api_path(&req.cms.config);
    let mut versions = versions_of(req, collection, id).await?;
    if versions.is_empty() {
        save_version(req, collection, SaveVersion::new(id.clone(), current)).await?;
        versions = versions_of(req, collection, id).await?;
    }
    let mut rows = Vec::new();
    for mut row in versions {
        let Some(Value::Object(version)) = row.shift_remove("version") else {
            continue;
        };
        let version = with_original(api, collection, version);
        let files = stored_files(api, collection, &version, false)?;
        rows.push((row, version, files));
    }

    let mut names = Vec::new();
    for file in outgoing {
        let newest = rows
            .iter()
            .find(|(_, _, files)| files.iter().any(|other| other.key == file.key));
        if let Some(id) = newest.and_then(|(row, ..)| row.id()) {
            names.push((file.key.clone(), id));
        }
    }
    let Some(store) = Store::of(req, collection)? else {
        return Ok(());
    };
    let mut copies = NewFiles::new(store);
    let mut renamed = HashMap::new();
    for (key, id) in names {
        let mut suffix = 0;
        let name = loop {
            let name = archived_name(&key, &id, suffix);
            match copies.copy(&key, name.clone()).await {
                Err(error) if is_taken(&error) => suffix += 1,
                copied => {
                    copied?;
                    break name;
                }
            }
        };
        renamed.insert(key, name);
    }
    remove_unless_saved(req, collection, copies);

    for (row, mut version, files) in rows {
        let mut has_changed = false;
        for file in files {
            let Some(name) = renamed.get(&file.key) else {
                continue;
            };
            for role in &file.roles {
                if let Some(entry) = entry(&mut version, role) {
                    rename(entry, name);
                    has_changed = true;
                }
            }
        }
        if !has_changed {
            continue;
        }
        update_version(req, collection, &row, version).await?;
    }
    Ok(())
}

pub(crate) fn archived_name(key: &str, id: &Id, suffix: usize) -> String {
    let start = key.rfind('/').map_or(0, |index| index + 1);
    let end = match key[start..].rfind('.') {
        None | Some(0) => key.len(),
        Some(index) => start + index,
    };
    let (stem, extension) = key.split_at(end);
    match suffix {
        0 => format!("{stem}-{id}{extension}"),
        suffix => format!("{stem}-{id}-{suffix}{extension}"),
    }
}

pub(crate) fn rename(entry: &mut Document, key: &str) {
    let Some(old) = entry.text("filename") else {
        return;
    };
    let base = key.rsplit('/').next().unwrap_or(key);
    let name = match old.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{base}"),
        None => base.to_owned(),
    };
    let old = format!("/{}", encode(old));
    if let Some((before, after)) = entry.text("url").and_then(|url| url.rsplit_once(&old)) {
        let url = format!("{before}/{}{after}", encode(&name));
        entry.insert("url".into(), url.into());
    }
    entry.insert("filename".into(), name.into());
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn old_files_are_named_after_their_version() {
        let id = Id::Number(7);
        assert_eq!(archived_name("a.b.png", &id, 0), "a.b-7.png");
        assert_eq!(archived_name("x.y/.env", &id, 2), "x.y/.env-7-2");
        let mut entry = document! { "filename": "a b.png", "url": "/a/a%20b.png?original=true" };
        rename(&mut entry, "folder/a b-7.png");
        assert_eq!(
            entry,
            document! { "filename": "a b-7.png", "url": "/a/a%20b-7.png?original=true" }
        );
    }
}
