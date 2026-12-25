use cargohold_contracts::{
    Document, Id, Req, Result, SanitizedCollection, Value,
    db::{Find, FindOne},
    field,
};
use cargohold_query::append_version;

use crate::save::db_context;

pub fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

pub async fn latest_version(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
    args: FindOne,
) -> Result<Option<Document>> {
    let ctx = db_context(req);
    if has_drafts(collection) {
        let latest = field("parent")
            .equals(id.clone())
            .and(field("latest").equals(true));
        let versions = Find {
            locale: args.locale.clone(),
            filter: append_version(args.filter.clone()).and(latest),
            ..Find::new(args.collection.as_str())
                .limit(1)
                .pagination(false)
                .sort("-updatedAt")
        };
        let versions = req.cms.db.find_versions(&ctx, versions).await?.docs;
        if let Some(mut version) = versions.into_iter().next()
            && let Some(Value::Object(mut doc)) = version.shift_remove("version")
        {
            doc.insert("id".into(), id.clone().into());
            return Ok(Some(doc));
        }
    }
    req.cms.db.find_one(&ctx, args).await
}
