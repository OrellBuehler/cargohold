use cargohold_contracts::{
    Document, DocumentExt, Error, FileLocation, FileRole, Function, Hook, ReadHookArgs, Req,
    Result, SanitizedCollection, SanitizedConfig, Value, document,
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

pub fn api_path(config: &SanitizedConfig) -> String {
    let [base, api] =
        [&config.base_path, &config.routes.api].map(|path| path.trim_end_matches('/'));
    format!("{base}{api}")
}

pub fn file_url(api: &str, collection: &str, filename: &str, is_original: bool) -> String {
    format!(
        "{api}/{collection}/file/{}{}",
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

pub async fn stored_doc(
    req: &Req,
    collection: &SanitizedCollection,
    doc: Document,
) -> Result<Document> {
    let mut doc = with_original(&api_path(&req.cms.config), collection, doc);
    let upload = collection.upload.get();
    let Some(store) = upload.and_then(|upload| upload.file_store.as_ref()) else {
        return Ok(doc);
    };
    let has = |name: &str, is_type: fn(&Value) -> bool| doc.get(name).is_some_and(is_type);
    let is_described = ["filename", "url", "mimeType"]
        .iter()
        .all(|name| has(name, Value::is_string))
        && has("filesize", Value::is_number);
    if is_managed(&doc) || !is_described || !store.has_legacy_file(req, &doc).await? {
        return Ok(doc);
    }
    let copy = |names: &[&str]| -> Document {
        let values = names.iter().filter_map(|name| {
            let value = doc.get(*name)?.clone();
            Some(((*name).to_owned(), value))
        });
        values.collect()
    };
    let original = copy(&[
        "_objectKey",
        "filename",
        "filesize",
        "height",
        "mimeType",
        "prefix",
        "url",
        "width",
    ]);
    let location = copy(&["_objectKey", "prefix"]);
    let variants = doc.get_mut("variants").and_then(Value::as_object_mut);
    let variants = variants.into_iter().flat_map(Document::values_mut);
    for variant in variants.filter_map(Value::as_object_mut) {
        variant.extend(location.clone());
    }
    doc.insert("original".into(), original.into());
    Ok(doc)
}

pub async fn stored_remote_doc(
    req: &Req,
    collection: &SanitizedCollection,
    doc: Document,
) -> Result<Document> {
    let upload = collection.upload.get();
    match upload.is_some_and(|upload| upload.file_store.is_some()) {
        true => stored_doc(req, collection, doc).await,
        false => Ok(doc),
    }
}

pub fn before_read() -> Hook<ReadHookArgs> {
    Function::new(|args: ReadHookArgs| async move {
        stored_doc(&args.req, &args.collection, args.doc).await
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Stored(String),
    BuiltOnRequest,
    Unmanaged,
}

pub fn status(
    api: &str,
    collection: &SanitizedCollection,
    doc: &Document,
    role: &FileRole,
    entry: &Document,
    is_generated: bool,
) -> Result<Option<Status>> {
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
    let upload = collection.upload.get();
    let store = upload.and_then(|upload| upload.file_store.as_ref());
    let is_own = is_generated
        || store.is_some()
        || has_url(is_original && has_separate_original(doc))
        || is_original && has_url(true);
    if !is_managed(doc) || !is_own {
        return Ok(Some(Status::Unmanaged));
    }
    let key = match store {
        None => filename.to_owned(),
        Some(store) => store.key(FileLocation {
            object_key: entry.text("_objectKey"),
            filename,
            prefix: entry.text("prefix"),
        })?,
    };
    if !is_safe_key(&key) {
        return Err(Error::internal("Unsafe managed storage key"));
    }
    Ok(Some(Status::Stored(key)))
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
                key,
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
