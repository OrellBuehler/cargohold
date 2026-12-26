use std::{collections::HashMap, io, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Error, FileContent, FileToSave, Id, Req, Result, SanitizedCollection,
    Upload, Value,
    db::{Find, UpdateVersion},
    document, field,
};
use cargohold_hooks::reject_write_in_validation;
use cargohold_versions::{SaveVersion, save_version};

use crate::{
    cleanup::{NewFiles, db_context, delete_unmanaged, remove_unless_saved, remove_when_unused},
    content::blocking,
    local::{create, directory, path_in},
    names::encode,
    stored::{StoredFile, entry, stored_files, with_original},
};

pub async fn store_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    files: Vec<FileToSave>,
) -> Result<()> {
    reject_write_in_validation(req)?;
    let Some(upload) = local_upload(collection).filter(|_| !files.is_empty()) else {
        return Ok(());
    };
    let directory = directory(upload)?;
    let stored = blocking(move || {
        std::fs::create_dir_all(&directory)?;
        let mut stored = NewFiles {
            directory,
            keys: Vec::new(),
            are_kept: false,
        };
        for file in files {
            create(&stored.directory, &file.filename, &file.content)?;
            stored.keys.push(file.filename);
        }
        Ok(stored)
    });
    remove_unless_saved(req, collection, stored.await?);
    Ok(())
}

pub(crate) fn local_upload(collection: &SanitizedCollection) -> Option<&Upload> {
    let upload = collection.upload.get();
    upload.filter(|upload| !upload.disable_local_storage)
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
    let api = &req.cms.config.routes.api;
    let current = with_original(api, collection, current.clone());
    let mut merged = current.clone();
    merged.extend(next.clone());
    let kept = stored_files(api, collection, &merged, true)?;
    let mut outgoing = stored_files(api, collection, &current, false)?;
    outgoing.retain(|file| kept.iter().all(|kept| kept.key != file.key));

    store_files(req, collection, files).await?;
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
    let api = &req.cms.config.routes.api;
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
    let Some(upload) = local_upload(collection) else {
        return Ok(());
    };
    let directory = directory(upload)?;
    let (copies, renamed) = blocking(move || {
        let mut copies = NewFiles {
            directory,
            keys: Vec::new(),
            are_kept: false,
        };
        let mut renamed = HashMap::new();
        for (key, id) in names {
            let source = FileContent::Path(path_in(&copies.directory, &key)?);
            let mut suffix = 0;
            let name = loop {
                let name = archived_name(&key, &id, suffix);
                match create(&copies.directory, &name, &source) {
                    Err(error) if is_taken(&error) => suffix += 1,
                    created => {
                        created?;
                        break name;
                    }
                }
            };
            copies.keys.push(name.clone());
            renamed.insert(key, name);
        }
        Ok((copies, renamed))
    })
    .await?;
    remove_unless_saved(req, collection, copies);

    for (row, mut version, files) in rows {
        let mut has_changed = false;
        for file in files {
            let Some(name) = renamed.get(&file.key) else {
                continue;
            };
            for role in &file.roles {
                if let Some(entry) = entry(&mut version, role) {
                    rename(entry, &file.key, name);
                    has_changed = true;
                }
            }
        }
        if !has_changed {
            continue;
        }
        let data = document! {
            "createdAt": row.get("createdAt"),
            "latest": row.get("latest"),
            "parent": row.get("parent"),
            "publishedLocale": row.get("publishedLocale"),
            "updatedAt": row.get("updatedAt"),
            "version": version,
        };
        let update = UpdateVersion {
            id: row.id(),
            ..UpdateVersion::new(collection.slug.as_str(), data)
        };
        req.cms.db.update_version(&db_context(req), update).await?;
    }
    Ok(())
}

pub(crate) fn is_taken(error: &Error) -> bool {
    let source = error.source.as_ref();
    source
        .and_then(|source| source.downcast_ref::<io::Error>())
        .is_some_and(|error| error.kind() == io::ErrorKind::AlreadyExists)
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

pub(crate) fn rename(entry: &mut Document, key: &str, name: &str) {
    let old = format!("/{}", encode(key));
    if let Some((before, after)) = entry.text("url").and_then(|url| url.rsplit_once(&old)) {
        let url = format!("{before}/{}{after}", encode(name));
        entry.insert("url".into(), url.into());
    }
    entry.insert("filename".into(), name.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_files_are_named_after_their_version() {
        let id = Id::Number(7);
        assert_eq!(archived_name("a.b.png", &id, 0), "a.b-7.png");
        assert_eq!(archived_name("x.y/.env", &id, 2), "x.y/.env-7-2");
        let mut entry = document! { "filename": "a b.png", "url": "/a/a%20b.png?original=true" };
        rename(&mut entry, "a b.png", "a b-7.png");
        assert_eq!(
            entry,
            document! { "filename": "a b-7.png", "url": "/a/a%20b-7.png?original=true" }
        );
    }
}
