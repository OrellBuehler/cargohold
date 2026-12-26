use std::{collections::HashSet, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Error, FileContent, FileRole, Id, Req, Result, SanitizedCollection,
};
use cargohold_versions::{SaveVersion, save_version};
use http::StatusCode;

use crate::{
    cleanup::{NewFiles, remove_unless_saved, remove_when_unused},
    content::blocking,
    local::{create, directory, path_in},
    output::{Names, filename_of},
    replace::{is_taken, local_upload, rename, versions_of},
    stored::{StoredFile, entries, entry, is_built_on_request, stored_files, with_original},
};

pub struct RenamedFiles {
    pub data: Document,
    pub stored: Document,
}

pub async fn rename_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
    current: Document,
    filename: &str,
) -> Result<RenamedFiles> {
    let api = &req.cms.config.routes.api;
    let stored = with_original(api, collection, current);
    let files = stored_files(api, collection, &stored, false)?;
    let main = stored.text("filename").unwrap_or_default();
    let original = stored
        .at("original.filename")
        .and_then(|name| name.as_str());
    let old = original.unwrap_or(main);
    if old.is_empty() || files.is_empty() {
        return bad_request("This upload has no managed files to rename.");
    }
    let stem = new_stem(filename, old)?;
    let main_stem = parts(base(main)).0;
    if stem == main_stem {
        return bad_request("The upload already has this filename.");
    }
    let names = new_names(&files, stem, main_stem);
    let is_used = |(name, own): (&String, &StoredFile)| {
        *name != own.key && files.iter().any(|file| file.key == *name)
    };
    if let Some((name, _)) = names.iter().zip(&files).find(|pair| is_used(*pair)) {
        let name = base(name);
        return bad_request(&format!("This upload already uses the filename {name}."));
    }

    let mut renamed = stored.clone();
    for (file, name) in files.iter().zip(&names) {
        for role in &file.roles {
            if let Some(entry) = entry(&mut renamed, role) {
                rename(entry, &file.key, name);
            }
        }
    }
    rename_unstored(req, collection, id, &mut renamed, stem, main_stem).await?;

    copy_files(req, collection, &files, names).await?;
    if collection.versions.is_enabled() && versions_of(req, collection, id).await?.is_empty() {
        save_version(
            req,
            collection,
            SaveVersion::new(id.clone(), stored.clone()),
        )
        .await?;
    }
    remove_when_unused(req, collection, files);

    let fields = ["filename", "original", "url", "variants"].into_iter();
    let data = fields.filter_map(|name| Some((name.into(), renamed.shift_remove(name)?)));
    Ok(RenamedFiles {
        data: data.collect(),
        stored,
    })
}

fn bad_request<T>(message: &str) -> Result<T> {
    Err(Error::api(message, StatusCode::BAD_REQUEST))
}

fn base(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

fn parts(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        None | Some(0) => (name, ""),
        Some(index) => name.split_at(index),
    }
}

fn new_stem<'a>(filename: &'a str, old: &str) -> Result<&'a str> {
    if matches!(filename, "" | "." | "..") || filename.contains(['/', '\\', '\0']) {
        return bad_request("Invalid filename.");
    }
    let (stem, extension) = parts(filename);
    if extension.to_lowercase() != parts(base(old)).1.to_lowercase() {
        return bad_request("The new filename must keep the original file extension.");
    }
    Ok(stem)
}

fn with_stem(name: &str, stem: &str, old_stem: &str) -> String {
    match name.strip_prefix(old_stem) {
        Some(rest) => format!("{stem}{rest}"),
        None => format!("{stem}-{name}"),
    }
}

fn new_names(files: &[StoredFile], stem: &str, old_stem: &str) -> Vec<String> {
    let is_main = |file: &StoredFile| file.roles.contains(&FileRole::Default);
    let new_name = |file: &StoredFile| {
        let name = base(&file.key);
        let folder = file.key.strip_suffix(name).unwrap_or_default();
        match !is_main(file) && file.roles.contains(&FileRole::Original) {
            true => format!("{folder}{stem}{}", parts(name).1),
            false => format!("{folder}{}", with_stem(name, stem, old_stem)),
        }
    };
    let main = files.iter().filter(|file| is_main(file));
    let mut planned: HashSet<String> = main.map(new_name).collect();
    let names = files.iter().map(|file| {
        let wanted = new_name(file);
        let end = wanted.len() - parts(base(&wanted)).1.len();
        let mut name = wanted.clone();
        let mut number = 1;
        while !is_main(file) && planned.contains(&name) {
            name = format!("{}-{number}{}", &wanted[..end], &wanted[end..]);
            number += 1;
        }
        planned.insert(name.clone());
        name
    });
    names.collect()
}

async fn rename_unstored(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
    renamed: &mut Document,
    stem: &str,
    old_stem: &str,
) -> Result<()> {
    let Some(upload) = collection.upload.get() else {
        return Ok(());
    };
    let original = renamed.get("original").and_then(filename_of);
    if let Some(original) = original.filter(|_| is_built_on_request(renamed)) {
        renamed.insert("filename".into(), original.into());
    }
    let names = entries(renamed).filter_map(|(_, entry)| entry.text("filename"));
    let mut used: HashSet<String> = names.map(str::to_owned).collect();
    let unstored = entries(renamed).filter_map(|(role, entry)| {
        let name = entry
            .text("filename")
            .filter(|_| is_built_on_request(entry));
        let prefix = entry.text("prefix").map(str::to_owned);
        matches!(role, FileRole::Variant(_)).then_some((role, name?.to_owned(), prefix))
    });
    for (role, name, prefix) in unstored.collect::<Vec<_>>() {
        let names = Names {
            collection,
            own_id: Some(id),
            prefix: prefix.as_deref(),
            req,
            upload,
        };
        let name = with_stem(&name, stem, old_stem);
        let is_unused = |name: &str| !used.contains(name);
        let name = names
            .free(name, !upload.disable_local_storage, is_unused)
            .await?;
        used.insert(name.clone());
        if let Some(entry) = entry(renamed, &role) {
            entry.insert("filename".into(), name.into());
        }
    }
    Ok(())
}

async fn copy_files(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    files: &[StoredFile],
    names: Vec<String>,
) -> Result<()> {
    let Some(upload) = local_upload(collection) else {
        return bad_request("No safe copy operation is available for this upload.");
    };
    let directory = directory(upload)?;
    let keys: Vec<String> = files.iter().map(|file| file.key.clone()).collect();
    let copies = blocking(move || {
        let mut copies = NewFiles {
            directory,
            keys: Vec::new(),
            are_kept: false,
        };
        for (key, name) in keys.iter().zip(names) {
            let source = FileContent::Path(path_in(&copies.directory, key)?);
            create(&copies.directory, &name, &source).map_err(|error| match is_taken(&error) {
                true => Error::api(
                    format!("A file named {} already exists.", base(&name)),
                    StatusCode::CONFLICT,
                ),
                false => error,
            })?;
            copies.keys.push(name);
        }
        Ok(copies)
    });
    remove_unless_saved(req, collection, copies.await?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(key: &str, roles: impl Into<Vec<FileRole>>) -> StoredFile {
        StoredFile {
            key: key.into(),
            roles: roles.into(),
        }
    }

    #[test]
    fn all_files_get_the_new_name() {
        let small = FileRole::Variant("small".into());
        let files = [
            file("a/old.jpg", [FileRole::Default]),
            file("a/old-original.png", [FileRole::Original]),
            file("a/old-10x10.jpg", [small.clone()]),
            file("a/other.jpg", [small]),
        ];
        assert_eq!(
            new_names(&files, "new", "old"),
            [
                "a/new.jpg",
                "a/new.png",
                "a/new-10x10.jpg",
                "a/new-other.jpg"
            ]
        );
        let files = [
            file("old.png", [FileRole::Default]),
            file("old-1.png", [FileRole::Original]),
        ];
        assert_eq!(new_names(&files, "new", "old"), ["new.png", "new-1.png"]);
    }

    #[test]
    fn new_names_are_checked() {
        assert_eq!(new_stem("b.c.PNG", "x/a.png").unwrap(), "b.c");
        assert_eq!(new_stem(".env", "env").unwrap(), ".env");
        for (name, old) in [
            ("a/b.png", "a.png"),
            ("..", ".."),
            ("a.jpg", "a.png"),
            ("", ""),
        ] {
            assert!(new_stem(name, old).is_err(), "{name}");
        }
    }
}
