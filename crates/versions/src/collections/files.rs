use cargohold_contracts::{
    AccessArgs, Document, DocumentExt, Error, Id, Req, Result, SanitizedCollection, Value, db,
    document, execute_access, field,
};
use cargohold_query::resolve_virtual_fields;

use crate::{db_context, locale_of};

pub async fn check_file_access(
    req: &Req,
    collection: &SanitizedCollection,
    id: Option<Id>,
    filename: &str,
) -> Result<Option<Document>> {
    let forbidden = || Error::forbidden(&req.i18n);
    if filename.contains("../") || filename.contains("..\\") {
        return Err(forbidden());
    }
    let args = AccessArgs {
        id: id.clone(),
        data: Some(document! { "filename": filename }.into()),
        is_reading_static_file: true,
        ..AccessArgs::new(req, &collection.slug)
    };
    let access = execute_access(collection.access.read.as_ref(), args, false).await?;
    let Some(id) = id else {
        return match access.filter() {
            Some(_) => Err(forbidden()),
            None => Ok(None),
        };
    };
    let access = access.filter().map(|filter| {
        resolve_virtual_fields(&req.cms.config, &collection.flattened_fields, filter)
    });
    let find = db::FindOne {
        filter: field("id").equals(id).and(access.unwrap_or_default()),
        locale: locale_of(req),
        ..db::FindOne::new(collection.slug.as_str())
    };
    let found = req.cms.db.find_one(&db_context(req), find).await?;
    found.map(Some).ok_or_else(forbidden)
}

pub(super) async fn check_version_files(
    req: &Req,
    collection: &SanitizedCollection,
    versions: &[Document],
) -> Result<()> {
    for version in versions {
        let parent = version.get("parent").and_then(Id::from_value);
        let filename = version.at("version.filename").and_then(Value::as_str);
        check_file_access(req, collection, parent, filename.unwrap_or_default()).await?;
    }
    Ok(())
}

pub(super) fn mark_file_urls(
    req: &Req,
    collection: &SanitizedCollection,
    doc: &mut Document,
    version: &Id,
) {
    let api = req.cms.config.routes.api.trim_end_matches('/');
    let server = req.cms.config.server_url.as_str();
    let folder = format!("{api}/{}/file/", collection.slug);
    let mark = |entry: &mut Document, name: &str| {
        let Some(url) = entry.text(name) else {
            return;
        };
        let own = url.strip_prefix(server).filter(|_| !server.is_empty());
        let path = own.unwrap_or(url);
        if !path.starts_with(&folder) || has_version(path) {
            return;
        }
        let separator = if url.contains('?') { '&' } else { '?' };
        let url = format!("{url}{separator}version={version}");
        entry.insert(name.into(), url.into());
    };
    mark(doc, "url");
    mark(doc, "thumbnailURL");
    if let Some(Value::Object(original)) = doc.get_mut("original") {
        mark(original, "url");
    }
    if let Some(Value::Object(variants)) = doc.get_mut("variants") {
        for variant in variants.values_mut().filter_map(Value::as_object_mut) {
            mark(variant, "url");
        }
    }
}

fn has_version(url: &str) -> bool {
    let query = url.split_once('?').map_or("", |(_, query)| query);
    query
        .split('&')
        .any(|part| part.split('=').next() == Some("version"))
}
