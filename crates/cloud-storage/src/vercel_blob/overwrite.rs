use cargohold_contracts::{
    Access, AccessArgs, Document, DocumentExt, Error, Find, Req, Result, UploadRequest, Value,
    execute_access, field,
};
use cargohold_files::{CloudFolder, with_filename};

#[derive(Clone, Debug)]
pub struct Source {
    pub collection: String,
    pub folder: CloudFolder,
}

fn file_names(doc: &Document) -> impl Iterator<Item = &str> {
    let variants = doc.get("variants").and_then(Value::as_object);
    let variants = variants.into_iter().flat_map(Document::values);
    let variants = variants.filter_map(|variant| variant.get("filename")?.as_str());
    doc.text("filename").into_iter().chain(variants)
}

async fn owners(req: &Req, source: &Source, filename: &str, key: &str) -> Result<Vec<Document>> {
    let Ok(collection) = req.cms.collection(&source.collection) else {
        return Ok(Vec::new());
    };
    let find = Find::new(source.collection.as_str())
        .depth(0)
        .draft(true)
        .filter(with_filename(collection, filename))
        .override_access(true)
        .pagination(false);
    let mut docs = req.cms.operations.read.find(req.clone(), find).await?.docs;
    docs.retain(|doc| {
        let prefix = doc.text("prefix").unwrap_or_default();
        file_names(doc).any(|name| {
            let own = source.folder.key(prefix, name);
            own.is_ok_and(|own| own == key)
        })
    });
    Ok(docs)
}

async fn can_update(req: &Req, slug: &str, doc: &Document) -> Result<bool> {
    let id = doc.id().unwrap_or_default();
    let args = AccessArgs {
        id: Some(id.clone()),
        ..AccessArgs::new(req, slug)
    };
    let rule = req.cms.collection(slug)?.access.update.as_ref();
    let filter = match execute_access(rule, args, true).await? {
        Access::Allow => return Ok(true),
        Access::Deny => return Ok(false),
        Access::Where(filter) => filter,
    };
    let find = Find::new(slug)
        .depth(0)
        .draft(true)
        .filter(field("id").equals(id).and(filter))
        .limit(1)
        .override_access(true)
        .pagination(false);
    let found = req.cms.operations.read.find(req.clone(), find).await?;
    Ok(!found.docs.is_empty())
}

pub async fn may_overwrite(
    req: &Req,
    sources: &[Source],
    folder: &CloudFolder,
    upload: &UploadRequest,
    override_access: bool,
) -> Result<bool> {
    let forbidden = || Error::forbidden(&req.i18n);
    let slug = &upload.collection_slug;
    if req.cms.collection(slug)?.versions.is_enabled() {
        return Ok(false);
    }
    let filename = &upload.filename;
    let prefix = upload.doc_prefix.as_deref().unwrap_or_default();
    let key = folder.upload_key(prefix, filename)?;
    if !folder.contains(&key) {
        return Err(forbidden());
    }
    let filename = key.rsplit('/').next().unwrap_or_default();
    let mut owner = None;
    for source in sources {
        for doc in owners(req, source, filename, &key).await? {
            if owner.replace((source, doc)).is_some() {
                return Err(forbidden());
            }
        }
    }
    let Some((source, doc)) = owner else {
        return Ok(false);
    };
    let is_own = source.collection == *slug;
    match is_own && (override_access || can_update(req, slug, &doc).await?) {
        true => Ok(true),
        false => Err(forbidden()),
    }
}
