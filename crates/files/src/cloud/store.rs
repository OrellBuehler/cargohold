use std::{collections::HashSet, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    Document, DocumentExt, Error, FileLocation, FileRole, FileStore, FileToSave, ImageSize, Req,
    Result, Value,
};

use super::{CloudUpload, Location, folder::object_folder};
use crate::{
    address::{origin, parse},
    stored::{api_path, entries, entry, entry_at, file_url},
};

fn destinations(doc: &Document, file: &FileToSave, filename: &str) -> Vec<FileRole> {
    let named: Vec<_> = entries(doc)
        .filter(|(_, entry)| entry.text("filename") == Some(filename))
        .collect();
    let role = file.role.as_ref();
    let own = named.iter().find(|(name, _)| Some(name) == role);
    let Some((role, own)) = own else {
        return named.into_iter().map(|(role, _)| role).collect();
    };
    let shares_object = |entry: &Document| entry.text("_objectKey") == own.text("_objectKey");
    let others = named
        .iter()
        .filter(|(name, entry)| name != role && shares_object(entry));
    let others = others.map(|(role, _)| role.clone());
    [role.clone()].into_iter().chain(others).collect()
}

fn place(url: &str) -> Option<String> {
    let parsed = match url.starts_with('/') {
        true => parse(&format!("http://payload.local{url}"), None).ok()?,
        false => parse(url, None).ok()?,
    };
    Some(match url.starts_with('/') {
        true => parsed.path().into(),
        false => format!("{}{}", origin(&parsed), parsed.path()),
    })
}

#[async_trait]
impl FileStore for Location {
    fn name(&self) -> &str {
        self.adapter.name()
    }

    fn key(&self, location: FileLocation<'_>) -> Result<String> {
        let folder = object_folder(location.object_key, location.prefix);
        self.folder.key(&folder, location.filename)
    }

    async fn stage(
        &self,
        req: &Req,
        doc: &mut Document,
        files: Vec<FileToSave>,
        keys: &mut Vec<String>,
    ) -> Result<Document> {
        let mut uploaded = HashSet::new();
        let mut metadata = Document::new();
        let original = req.file.as_ref();
        let is_with_provider = original.is_some_and(|file| file.provider_original.is_some());
        for file in files {
            let filename = file.filename.rsplit('/').next().unwrap_or_default();
            let roles = destinations(doc, &file, filename);
            if roles.is_empty() && is_with_provider {
                continue;
            }
            let Some(first) = roles.first().and_then(|role| entry_at(doc, role)) else {
                return Err(Error::internal(format!(
                    "No stored representation describes {filename}"
                )));
            };
            let mime_type = first.text("mimeType").or(doc.text("mimeType"));
            let mime_type = mime_type.unwrap_or("application/octet-stream").to_owned();
            let find = |name: &str| {
                let mut entries = roles.iter().filter_map(|role| entry_at(doc, role));
                entries
                    .find_map(|entry| entry.text(name))
                    .map(str::to_owned)
            };
            let prefix = self
                .folder
                .upload_prefix(&find("prefix").unwrap_or_default());
            let object_key = find("_objectKey");
            for role in &roles {
                if let Some(entry) = entry(doc, role) {
                    entry.insert("prefix".into(), prefix.as_str().into());
                    entry.shift_remove("_objectKey");
                    let object_key = object_key.as_deref();
                    entry.extend(object_key.map(|key| ("_objectKey".into(), key.into())));
                }
            }
            let folder = object_folder(object_key.as_deref(), Some(&prefix));
            let key = self.folder.upload_key(&folder, filename)?;
            if !uploaded.insert(key.clone()) {
                return Err(Error::internal(format!(
                    "Duplicate managed cloud file: {key}"
                )));
            }
            keys.push(key.clone());
            let mut known = doc.clone();
            known.insert("prefix".into(), folder.into());
            let upload = CloudUpload {
                collection: self.collection.clone(),
                content: file.content,
                doc: known.clone(),
                filename: filename.into(),
                key,
                mime_type,
                req: req.clone(),
            };
            let returned = self.adapter.upload(upload).await?;
            let is_new = |(name, value): &(String, Value)| known.get(name) != Some(value);
            metadata.extend(returned.into_iter().filter(is_new));
        }
        metadata.shift_remove("prefix");
        metadata.shift_remove("_objectKey");
        Ok(metadata)
    }

    async fn copy(&self, req: &Req, from: &str, to: &str) -> Result<()> {
        self.adapter.copy(req, from, to).await
    }

    async fn delete(&self, req: &Req, key: &str) -> Result<()> {
        self.adapter.delete(req, key).await
    }

    async fn has_legacy_file(&self, req: &Req, doc: &Document) -> Result<bool> {
        let folder = object_folder(doc.text("_objectKey"), doc.text("prefix"));
        let collection = req.cms.collection(&self.collection)?;
        let variants = collection.upload.get().map(|upload| &upload.variants);
        let shared = Arc::new(doc.clone());
        for (role, entry) in entries(doc) {
            let variant = match &role {
                FileRole::Original => continue,
                FileRole::Default => None,
                FileRole::Variant(name) => {
                    let mut variants = variants.into_iter().flatten();
                    variants.find(|variant| variant.name == *name)
                }
            };
            let Some(filename) = entry.text("filename") else {
                if role == FileRole::Default {
                    return Ok(false);
                }
                continue;
            };
            let variant: Option<ImageSize> = variant.cloned();
            let expected = self.url(&shared, filename, folder.clone(), variant).await?;
            let expected = match expected {
                Some(url) => url.as_str().map(str::to_owned),
                None => {
                    let api = &api_path(&req.cms.config);
                    Some(file_url(api, &self.collection, filename, false))
                }
            };
            let actual = entry.text("url").and_then(place);
            if actual.is_none() || actual != expected.as_deref().and_then(place) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
