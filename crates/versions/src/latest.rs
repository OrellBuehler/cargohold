use cargohold_contracts::{
    Clause, Condition, Document, Id, Page, Req, Result, SanitizedCollection, Sort, Value, Where,
    db::{Find, FindOne},
    field,
};

use crate::save::db_context;

pub fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

fn version_path(path: &str) -> String {
    match path {
        "id" => "parent".into(),
        path => format!("version.{path}"),
    }
}

pub fn version_filter(filter: Where) -> Where {
    let nested = |filters: Vec<Where>| filters.into_iter().map(version_filter).collect();
    let clauses = filter.0.into_iter().map(|clause| match clause {
        Clause::And(filters) => Clause::And(nested(filters)),
        Clause::Or(filters) => Clause::Or(nested(filters)),
        Clause::Field(condition) => Clause::Field(Condition {
            path: version_path(&condition.path),
            ..condition
        }),
        Clause::Invalid(reason) => Clause::Invalid(reason),
    });
    Where(clauses.collect())
}

pub fn draft_sort(collection: &SanitizedCollection, sort: Option<&Sort>) -> Sort {
    let newest = Sort::from("-createdAt");
    let sort = sort
        .filter(|sort| !sort.is_empty())
        .or(collection.default_sort.as_ref())
        .unwrap_or(&newest);
    let keys = sort.keys().map(|key| {
        let direction = if key.descending { "-" } else { "" };
        format!("{direction}{}", version_path(key.path))
    });
    Sort(keys.collect())
}

pub async fn find_drafts(req: &Req, collection: &SanitizedCollection, args: Find) -> Result<Page> {
    let args = Find {
        sort: Some(draft_sort(collection, args.sort.as_ref())),
        filter: version_filter(args.filter),
        ..args
    };
    req.cms.db.query_drafts(&db_context(req), args).await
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
            filter: version_filter(args.filter.clone()).and(latest),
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
