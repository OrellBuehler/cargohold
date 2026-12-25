use cargohold_contracts::{
    BuildTableState, CollectionSlugs, Document, Error, Find, FindById, Join, Joins, Node, Page,
    Result, Select, TableStateResult, Value, json,
};
use http::StatusCode;
use serde::Deserialize;
use tracing::error;

use crate::{
    build_form_state::formatted,
    columns::{self, Allowed},
    context::Context,
    preferences,
    table::{self, Links, TableArgs},
};

fn nested(path: &str, value: Value) -> Value {
    path.rsplit('.')
        .fold(value, |value, name| json!({ (name): value }))
}

async fn joined(context: &Context, args: &BuildTableState) -> Result<Page> {
    let req = &context.req;
    let Some(parent) = &args.parent else {
        let message = "Unexpected array of collectionSlug, parent must be provided";
        return Err(Error::api(message, StatusCode::INTERNAL_SERVER_ERROR));
    };
    let query = args.query.as_ref();
    let join = Join {
        limit: query.and_then(|query| query.limit),
        sort: query.and_then(|query| query.sort.clone()),
        filter: query.and_then(|query| query.filter.clone()),
        ..Join::default()
    };
    let path = parent.join_path.as_str();
    let joins = std::iter::once((path.to_owned(), Some(join))).collect();
    let mut find = FindById::new(parent.collection_slug.as_str(), parent.id.clone())
        .depth(1)
        .joins(Joins::Paths(joins));
    if let Value::Object(select) = nested(path, true.into()) {
        find = find.select(Select(select));
    }
    let found = req
        .cms
        .operations
        .read
        .find_by_id(req.clone(), find)
        .await?;
    let found = found.ok_or_else(|| Error::not_found(&req.i18n))?;
    let mut value = &Value::Object(found);
    for segment in path.split('.') {
        value = value.get(segment).unwrap_or(&Value::Null);
    }
    let docs = value.get("docs").and_then(Value::as_array);
    let docs = docs.into_iter().flatten().filter_map(Value::as_object);
    let docs: Vec<Document> = docs.cloned().collect();
    let total = value.get("totalDocs").and_then(Value::as_i64);
    let total = total.unwrap_or(docs.len() as i64);
    let mut page = Page {
        info: cargohold_contracts::PageInfo::new(total, docs.len() as i64, 1),
        docs,
    };
    page.info.has_next_page = value.get("hasNextPage").is_some_and(|next| *next == true);
    Ok(page)
}

async fn build(context: &Context, args: BuildTableState) -> Result<TableStateResult> {
    let req = &context.req;
    let config = &req.cms.config;
    let key = match (&args.parent, &args.collection_slug) {
        (Some(parent), _) => format!("{}-{}", parent.collection_slug, parent.join_path),
        (None, CollectionSlugs::One(slug)) => format!("collection-{slug}"),
        (None, CollectionSlugs::Many(slugs)) => format!("collection-{}", slugs.join(",")),
    };
    let query = args.query.as_ref();
    let mut changes = Document::new();
    if let Some(columns) = &args.columns {
        changes.insert("columns".into(), json!(columns));
    }
    if let Some(limit) = query.and_then(|query| query.limit) {
        changes.insert("limit".into(), limit.into());
    }
    if let Some(sort) = query.and_then(|query| query.sort.as_ref()) {
        changes.insert("sort".into(), sort.0.join(",").into());
    }
    let stored = preferences::merge(req, &key, changes.into()).await?;

    let given = args.data.clone().filter(|_| query.is_none());
    let data = match (given, &args.collection_slug) {
        (Some(data), _) => data,
        (None, CollectionSlugs::Many(_)) => joined(context, &args).await?,
        (None, CollectionSlugs::One(slug)) => {
            let mut find = Find::new(slug.as_str()).depth(0).draft(true);
            if let Some(query) = query {
                find.limit = query.limit;
                find.page = query.page;
                find.sort.clone_from(&query.sort);
                find.filter = query.filter.clone().unwrap_or_default();
            }
            req.cms.operations.read.find(req.clone(), find).await?
        }
    };
    let permitted = |slug: &str| {
        let own = context.permissions.collections.get(slug)?;
        own.fields.as_ref().map(|fields| json!(fields))
    };
    let (table, filters) = match &args.collection_slug {
        CollectionSlugs::One(slug) => {
            let collection = req.cms.collection(slug)?;
            let fields = permitted(slug);
            let allowed = Allowed::of(fields.as_ref());
            let columns = columns::of_collection(collection, allowed, args.columns);
            let links = Links {
                req,
                collection,
                hierarchy_parent: None,
                view_type: None,
            };
            let table = table::table(TableArgs {
                fields: &collection.fields,
                allowed,
                columns: &columns,
                docs: &data.docs,
                links: Some(links),
            });
            (table.await?, table::filters(collection))
        }
        CollectionSlugs::Many(slugs) => {
            let columns = columns::of_collections(req, slugs, permitted, args.columns);
            let mut fields: Vec<cargohold_contracts::Field> = Vec::new();
            for field in slugs
                .iter()
                .filter_map(|slug| config.collection(slug))
                .flat_map(|collection| &collection.fields)
            {
                let is_known =
                    field.affects_data() && fields.iter().any(|known| known.name() == field.name());
                if !is_known {
                    fields.push(field.clone());
                }
            }
            let table = table::table(TableArgs {
                fields: &fields,
                allowed: Allowed::All,
                columns: &columns,
                docs: &[],
                links: None,
            });
            (table.await?, Node::default())
        }
    };
    Ok(TableStateResult {
        client_config: None,
        data,
        preferences: Document::deserialize(stored).ok(),
        rendered_filters: filters,
        table,
    })
}

pub(crate) async fn call(context: &Context, args: BuildTableState) -> Value {
    match build(context, args).await {
        Ok(result) => json!(result),
        Err(error) if error.status == StatusCode::UNAUTHORIZED => Value::Null,
        Err(error) => {
            error!("There was an error building form state: {error}");
            formatted(&context.req, &error)
        }
    }
}
