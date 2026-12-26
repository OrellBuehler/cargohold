use cargohold_contracts::{
    Document, DocumentExt, Error, Find, Req, ReservedObject, Result, Select, UploadHandlerArgs,
    UploadRequest, Value, document,
};

use crate::{
    checks::check_client_upload,
    names::{base_name, safe_name},
    output::Names,
    prefix::{join, sanitize_prefix},
    receipt::Receipt,
    serve::with_filename,
    signed::uuid,
    stored::requested,
};

#[derive(Clone, Debug, Default)]
pub struct CloudFolder {
    pub is_composite: bool,
    pub prefix: String,
}

#[derive(Clone, Debug, Default)]
pub struct Reserved {
    pub filename: String,
    pub key: String,
    pub object_key: String,
    pub prefix: String,
    pub upload_reference: Value,
}

impl From<Reserved> for ReservedObject {
    fn from(reserved: Reserved) -> Self {
        Self {
            object_key: reserved.object_key,
            filename: reserved.filename,
            prefix: reserved.prefix,
            storage_file_path: reserved.key,
        }
    }
}

pub(crate) fn object_folder(object_key: Option<&str>, prefix: Option<&str>) -> String {
    let clean = |part: Option<&str>| sanitize_prefix(part.unwrap_or_default());
    join(&[&clean(prefix), &clean(object_key)])
}

impl CloudFolder {
    pub fn new(prefix: impl Into<String>, is_composite: bool) -> Self {
        Self {
            is_composite,
            prefix: prefix.into(),
        }
    }

    pub fn contains(&self, path: &str) -> bool {
        let prefix = sanitize_prefix(&self.prefix);
        let rest = path.strip_prefix(prefix.as_str());
        prefix.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    fn place(&self, prefix: &str) -> String {
        let (own, prefix) = (sanitize_prefix(&self.prefix), sanitize_prefix(prefix));
        match prefix.as_str() {
            "" => own,
            prefix if self.contains(prefix) => prefix.into(),
            prefix => join(&[&own, prefix]),
        }
    }

    pub fn doc_prefix(&self, prefix: &str) -> String {
        match sanitize_prefix(prefix) {
            prefix if self.is_composite || prefix.is_empty() => prefix,
            prefix => self.place(&prefix),
        }
    }

    pub(crate) fn upload_prefix(&self, prefix: &str) -> String {
        match self.is_composite {
            true => self.doc_prefix(prefix),
            false => self.place(prefix),
        }
    }

    pub fn upload_key(&self, prefix: &str, filename: &str) -> Result<String> {
        let filename = base_name(filename)?;
        Ok(match self.is_composite {
            true => self.composite_key(prefix, &filename),
            false => join(&[&self.place(prefix), &filename]),
        })
    }

    fn composite_key(&self, prefix: &str, filename: &str) -> String {
        let own = sanitize_prefix(&self.prefix);
        join(&[&own, &sanitize_prefix(prefix), filename])
    }

    pub fn key(&self, prefix: &str, filename: &str) -> Result<String> {
        let filename = base_name(filename)?;
        if self.is_composite {
            return Ok(self.composite_key(prefix, &filename));
        }
        let folder = match sanitize_prefix(prefix).as_str() {
            "" => sanitize_prefix(&self.prefix),
            prefix => prefix.into(),
        };
        Ok(join(&[&folder, &filename]))
    }

    pub async fn key_of(&self, args: &UploadHandlerArgs) -> Result<String> {
        self.key(&self.prefix_of(args).await?, &args.filename)
    }

    async fn prefix_of(&self, args: &UploadHandlerArgs) -> Result<String> {
        if let Some(doc) = &args.doc {
            return Ok(folder_of_file(doc, args));
        }
        let reference = args.upload_reference.as_ref().and_then(Value::as_object);
        if let Some(reference) = reference
            && let Some(prefix) = reference.text("prefix")
        {
            let prefix = self.doc_prefix(prefix);
            return Ok(object_folder(reference.text("_objectKey"), Some(&prefix)));
        }
        let req = &args.req;
        let select = ["_objectKey", "filename", "original", "prefix", "variants"];
        let collection = req.cms.collection(&args.collection)?;
        let find = Find::new(args.collection.as_str())
            .depth(0)
            .draft(true)
            .filter(with_filename(collection, &args.filename))
            .limit(1)
            .override_access(false)
            .pagination(false)
            .select(Select::include(select))
            .show_hidden_fields(true);
        let found = req.cms.operations.read.find(req.clone(), find).await?;
        let doc = found.docs.first();
        Ok(doc.map_or_else(String::new, |doc| folder_of_file(doc, args)))
    }

    pub async fn reserve(
        &self,
        req: &Req,
        upload: &UploadRequest,
        adapter_data: Option<Document>,
    ) -> Result<Reserved> {
        let collection = req.cms.collection(&upload.collection_slug)?;
        let config = collection.upload.get();
        let config = config.ok_or_else(|| Error::forbidden(&req.i18n))?;
        check_client_upload(config, &upload.filename, &upload.mime_type)?;
        let names = Names {
            collection,
            own_id: None,
            prefix: None,
            req,
            upload: config,
        };
        let filename = safe_name(&upload.filename, None)?;
        let filename = names.free(filename, false, |_| true).await?;
        let prefix = upload.doc_prefix.as_deref();
        let prefix = match prefix.filter(|prefix| self.is_composite || !prefix.is_empty()) {
            None if !self.is_composite => &self.prefix,
            prefix => prefix.unwrap_or_default(),
        };
        let prefix = self.doc_prefix(prefix);
        let object_key = uuid()?;
        let key = self.upload_key(&join(&[&prefix, &object_key]), &filename)?;
        let receipt = Receipt {
            adapter_data,
            collection_slug: collection.slug.clone(),
            file_prefix: prefix.clone(),
            filename: filename.clone(),
            object_key: Some(object_key.clone()),
            storage_file_path: key.clone(),
            ..Receipt::default()
        };
        let upload_reference = document! {
            "_objectKey": object_key.as_str(),
            "prefix": prefix.as_str(),
            "signedReceipt": receipt.sign(req)?,
        };
        Ok(Reserved {
            filename,
            key,
            object_key,
            prefix,
            upload_reference: upload_reference.into(),
        })
    }

    pub fn overwrite(&self, req: &Req, upload: &UploadRequest) -> Result<Reserved> {
        let config = req.cms.collection(&upload.collection_slug)?.upload.get();
        let config = config.ok_or_else(|| Error::forbidden(&req.i18n))?;
        check_client_upload(config, &upload.filename, &upload.mime_type)?;
        let filename = base_name(&upload.filename)?;
        let prefix = upload.doc_prefix.as_deref().unwrap_or_default();
        let key = self.upload_key(prefix, &filename)?;
        let prefix = self.doc_prefix(prefix);
        let receipt = Receipt {
            allow_overwrite: true,
            collection_slug: upload.collection_slug.clone(),
            file_prefix: prefix.clone(),
            filename: filename.clone(),
            storage_file_path: key.clone(),
            ..Receipt::default()
        };
        let upload_reference = document! {
            "prefix": prefix.as_str(),
            "signedReceipt": receipt.sign(req)?,
        };
        Ok(Reserved {
            filename,
            key,
            object_key: String::new(),
            prefix,
            upload_reference: upload_reference.into(),
        })
    }
}

fn folder_of_file(doc: &Document, args: &UploadHandlerArgs) -> String {
    let entry = requested(doc, &args.filename, args.is_original).map_or(doc, |(_, entry)| entry);
    let original = doc.at("original.filename").and_then(Value::as_str);
    let has_original = original.is_some_and(|name| !name.is_empty());
    let get = |name: &str| {
        let shared = doc.text(name).filter(|_| !has_original);
        entry.text(name).or(shared)
    };
    object_folder(get("_objectKey"), get("prefix"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_files_stay_in_the_folder_of_the_collection() {
        let plain = CloudFolder::new("media", false);
        let composite = CloudFolder::new("media", true);
        for (prefix, folder, key, composite_key) in [
            ("", "media", "media/a.png", "media/a.png"),
            ("media", "media", "media/a.png", "media/media/a.png"),
            ("media/b", "media/b", "media/b/a.png", "media/media/b/a.png"),
            (
                "mediab",
                "media/mediab",
                "mediab/a.png",
                "media/mediab/a.png",
            ),
            ("../b", "media/b", "b/a.png", "media/b/a.png"),
        ] {
            assert_eq!(plain.upload_prefix(prefix), folder);
            let upload_key = plain.upload_key(prefix, "a.png").unwrap();
            assert_eq!(upload_key, format!("{folder}/a.png"));
            assert_eq!(plain.key(prefix, "a.png").unwrap(), key);
            assert_eq!(composite.key(prefix, "a.png").unwrap(), composite_key);
            assert_eq!(
                composite.upload_key(prefix, "a.png").unwrap(),
                composite_key
            );
        }
        assert_eq!(plain.doc_prefix(""), "");
        assert_eq!(plain.doc_prefix("b"), "media/b");
        assert_eq!(composite.doc_prefix("b"), "b");
        assert_eq!(object_folder(Some("id"), Some("a/")), "a/id");
        assert_eq!(object_folder(Some("id"), None), "id");
    }
}
