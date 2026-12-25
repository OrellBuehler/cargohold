use cargohold_contracts::{
    Document, DocumentExt, Error, FileRole, Function, Hook, ReadHookArgs, Result,
    SanitizedCollection, Value, document,
};

use crate::names::encode;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFile {
    pub key: String,
    pub roles: Vec<FileRole>,
}

pub fn is_built_on_request(entry: &Document) -> bool {
    entry.get("_stored") == Some(&Value::Bool(false))
}

pub fn is_managed(doc: &Document) -> bool {
    doc.at("original.filename").is_some_and(Value::is_string)
}

pub fn is_safe_key(key: &str) -> bool {
    !key.contains(['\\', '\0'])
        && key
            .split('/')
            .all(|segment| !["", ".", ".."].contains(&segment))
}

pub fn file_url(api: &str, collection: &str, filename: &str, is_original: bool) -> String {
    format!(
        "{}/{collection}/file/{}{}",
        if api == "/" { "" } else { api },
        encode(filename),
        if is_original { "?original=true" } else { "" }
    )
}

pub fn has_separate_original(doc: &Document) -> bool {
    let key = |path: &str| doc.at(path).filter(|key| !key.is_null());
    let name = doc.at("original.filename").and_then(Value::as_str);
    name.is_some_and(|name| !name.is_empty())
        && name == doc.text("filename")
        && (is_built_on_request(doc) || key("original._objectKey") != key("_objectKey"))
}

pub fn entry_at<'a>(doc: &'a Document, role: &FileRole) -> Option<&'a Document> {
    entries(doc)
        .find(|(own, _)| own == role)
        .map(|(_, entry)| entry)
}

pub fn entry<'a>(doc: &'a mut Document, role: &FileRole) -> Option<&'a mut Document> {
    match role {
        FileRole::Default => Some(doc),
        FileRole::Original => doc.get_mut("original")?.as_object_mut(),
        FileRole::Variant(name) => doc.get_mut("variants")?.get_mut(name)?.as_object_mut(),
    }
}

pub fn with_original(api: &str, collection: &SanitizedCollection, mut doc: Document) -> Document {
    let has_original = doc
        .get("original")
        .and_then(Value::as_object)
        .is_some_and(|original| original.values().any(|value| !value.is_null()));
    let Some(upload) = collection.upload.get() else {
        return doc;
    };
    if has_original || upload.disable_local_storage || upload.adapter.is_some() {
        return doc;
    }
    let (Some(filename), Some(url), Some(filesize), Some(mime_type)) = (
        doc.text("filename"),
        doc.text("url"),
        doc.get("filesize").filter(|size| size.is_number()),
        doc.text("mimeType"),
    ) else {
        return doc;
    };
    if url != file_url(api, &collection.slug, filename, false) || !is_safe_key(filename) {
        return doc;
    }
    let mut original = document! {
        "filename": filename, "filesize": filesize, "mimeType": mime_type, "url": url,
    };
    for side in ["width", "height"] {
        let value = doc.get(side).filter(|side| side.is_number());
        original.extend(value.map(|value| (side.into(), value.clone())));
    }
    doc.insert("original".into(), original.into());
    doc
}

pub fn before_read() -> Hook<ReadHookArgs> {
    Function::new(|args: ReadHookArgs| {
        let api = &args.req.cms.config.routes.api;
        with_original(api, &args.collection, args.doc)
    })
}

pub fn entries(doc: &Document) -> impl Iterator<Item = (FileRole, &Document)> {
    let original = doc.get("original").and_then(Value::as_object);
    let variants = doc.get("variants").and_then(Value::as_object);
    let variants = variants
        .into_iter()
        .flatten()
        .filter_map(|(name, entry)| Some((FileRole::Variant(name.clone()), entry.as_object()?)));
    [
        (FileRole::Default, Some(doc)),
        (FileRole::Original, original),
    ]
    .into_iter()
    .filter_map(|(role, entry)| Some((role, entry?)))
    .chain(variants)
}

pub fn requested<'a>(
    doc: &'a Document,
    filename: &str,
    wants_original: bool,
) -> Option<(FileRole, &'a Document)> {
    let has_name = |entry: &Document| entry.text("filename") == Some(filename);
    let is_original = |role: &FileRole| *role == FileRole::Original;
    let mut original = entries(doc).filter(|(role, entry)| is_original(role) && has_name(entry));
    if let Some(original) = original.next()
        && (wants_original || !has_name(doc))
    {
        return Some(original);
    }
    entries(doc).find(|(role, entry)| !is_original(role) && has_name(entry))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status<'a> {
    Stored(&'a str),
    BuiltOnRequest,
    Unmanaged,
}

pub fn status<'a>(
    api: &str,
    collection: &SanitizedCollection,
    doc: &Document,
    role: &FileRole,
    entry: &'a Document,
    is_generated: bool,
) -> Result<Option<Status<'a>>> {
    let Some(filename) = entry.text("filename") else {
        return Ok(None);
    };
    let is_original = *role == FileRole::Original;
    if is_built_on_request(entry) {
        return Ok(Some(match is_original {
            true => Status::Unmanaged,
            false => Status::BuiltOnRequest,
        }));
    }
    let has_url = |is_original| {
        let url = file_url(api, &collection.slug, filename, is_original);
        entry.text("url") == Some(url.as_str())
    };
    let is_own = is_generated
        || has_url(is_original && has_separate_original(doc))
        || is_original && has_url(true);
    if !is_managed(doc) || !is_own {
        return Ok(Some(Status::Unmanaged));
    }
    if !is_safe_key(filename) {
        return Err(Error::internal("Unsafe managed storage key"));
    }
    Ok(Some(Status::Stored(filename)))
}

pub fn stored_files(
    api: &str,
    collection: &SanitizedCollection,
    doc: &Document,
    is_generated: bool,
) -> Result<Vec<StoredFile>> {
    let mut files: Vec<StoredFile> = Vec::new();
    for (role, entry) in entries(doc) {
        let status = status(api, collection, doc, &role, entry, is_generated)?;
        let Some(Status::Stored(key)) = status else {
            continue;
        };
        match files.iter_mut().find(|file| file.key == key) {
            Some(file) => file.roles.push(role),
            None => files.push(StoredFile {
                key: key.into(),
                roles: vec![role],
            }),
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::Collection;

    use super::*;

    #[test]
    fn files_are_found_by_their_address() {
        let collection = SanitizedCollection::from(Collection::new("media").upload(true));
        let url = |name: &str| format!("/api/media/file/{name}");
        let doc = document! {
            "filename": "a b.png", "url": url("a%20b.png"), "filesize": 1, "mimeType": "image/png",
            "variants": {
                "small": { "filename": "small.png", "url": url("small.png") },
                "same": { "filename": "small.png", "url": url("small.png") },
                "other": { "filename": "other.png", "url": "https://example.com/other.png" },
                "later": { "filename": "later.png", "url": url("later.png"), "_stored": false },
            },
        };
        assert_eq!(stored_files("/api", &collection, &doc, false).unwrap(), []);
        let doc = with_original("/api", &collection, doc);
        let files = stored_files("/api", &collection, &doc, false).unwrap();
        let variant = |name: &str| FileRole::Variant(name.into());
        assert_eq!(
            files,
            [
                StoredFile {
                    key: "a b.png".into(),
                    roles: vec![FileRole::Default, FileRole::Original],
                },
                StoredFile {
                    key: "small.png".into(),
                    roles: vec![variant("small"), variant("same")],
                },
            ]
        );
        let files = stored_files("/api", &collection, &doc, true).unwrap();
        assert_eq!(files.len(), 3);
    }

    #[test]
    fn a_shared_name_means_the_main_file() {
        let doc = document! {
            "filename": "a.png", "original": { "filename": "a.png" },
            "variants": { "small": { "filename": "b.png" }, "none": null },
        };
        let role =
            |name: &str, is_original| requested(&doc, name, is_original).map(|(role, _)| role);
        assert_eq!(role("a.png", false), Some(FileRole::Default));
        assert_eq!(role("a.png", true), Some(FileRole::Original));
        assert_eq!(role("b.png", true), Some(FileRole::Variant("small".into())));
        assert_eq!(role("c.png", false), None);
    }

    #[test]
    fn unsafe_names_are_refused() {
        for key in ["../a", "a/../b", "/a", "a\\b", "", "a//b", "a\0"] {
            assert!(!is_safe_key(key), "{key}");
        }
        assert!(is_safe_key("a/b..c.png"));
    }
}
