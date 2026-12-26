use cargohold_contracts::{
    Count, Error, Find, Id, Load, Relation, Req, Result, Select, Sort, Value, field, json,
};
use cargohold_hooks::join_all;

use super::{Args, Join, Relationship, to_value};
use crate::execute::Scope;

struct Loading<'a> {
    req: &'a Req,
    field: &'a Relationship,
    draft: bool,
    select: Option<Select>,
}

impl Loading<'_> {
    async fn load(&self, value: &Value) -> Result<Option<Value>> {
        let (slug, id) = match &self.field.relation_to {
            Relation::One(slug) => (slug.as_str(), value),
            Relation::Many(_) => (
                value["relationTo"].as_str().unwrap_or_default(),
                &value["value"],
            ),
        };
        let is_open = self
            .req
            .cms
            .config
            .collection(slug)
            .is_some_and(|collection| !collection.graphql.is_disabled());
        let Some(id) = Id::from_value(id).filter(|_| is_open) else {
            return Ok(None);
        };
        let mut load = Load::new(slug, id)
            .current_depth(0)
            .depth(0)
            .draft(self.draft);
        load.select = self.select.clone();
        let document = self.req.data_loader.load(self.req, load).await?;
        Ok(document.map(|mut document| match &self.field.relation_to {
            Relation::One(_) => document.into(),
            Relation::Many(_) => {
                document.insert("collection".into(), slug.into());
                json!({ "relationTo": slug, "value": document })
            }
        }))
    }
}

pub async fn load(
    scope: &Scope,
    field: &Relationship,
    args: Args<'_>,
    select: Option<Select>,
    value: &Value,
) -> Result<Value> {
    let loading = Loading {
        req: &args.localized(&scope.req),
        field,
        draft: args.flag("draft").unwrap_or(scope.draft),
        select,
    };
    if !field.has_many {
        return Ok(loading.load(value).await?.unwrap_or_default());
    }
    let values = value.as_array().map_or(&[][..], Vec::as_slice);
    let docs = join_all(
        values
            .iter()
            .map(|value| -> cargohold_contracts::BoxFuture<'_, _> {
                Box::pin(loading.load(value))
            }),
    )
    .await?;
    Ok(docs.into_iter().flatten().collect())
}

pub async fn join(
    scope: &Scope,
    join: &Join,
    args: Args<'_>,
    select: Option<Select>,
    id: Option<&Value>,
) -> Result<Value> {
    let Relation::One(collection) = &join.collection else {
        return Err(Error::internal(
            "GraphQL with array of join.field.collection is not implemented",
        ));
    };
    let req = &scope.req;
    let id = id.cloned().unwrap_or_default();
    let target = if join.is_polymorphic {
        json!({ "relationTo": join.parent_collection, "value": id })
    } else {
        id
    };
    let filter = args.filter().and(field(join.on.as_str()).equals(target));
    let limit = args.number("limit");
    let has_count = args.is_on("count");
    let read = &req.cms.operations.read;
    if has_count && limit == Some(0) {
        let args = Count::new(collection.as_str()).filter(filter);
        return to_value(&read.count(req.clone(), args).await?);
    }
    let mut find = Find::new(collection.as_str())
        .depth(0)
        .draft(args.flag("draft").unwrap_or(scope.draft))
        .limit(
            limit
                .filter(|limit| *limit > 0)
                .map_or(0, |limit| limit + 1),
        )
        .pagination(has_count)
        .filter(filter);
    find.page = args.number("page");
    find.select = select;
    let sort = args.text("sort").filter(|sort| !sort.is_empty());
    find.sort = sort.map(|sort| Sort(vec![sort.into()]));
    let mut page = read.find(req.clone(), find).await?;
    let found = page.docs.len() as i64;
    let has_next_page = match limit {
        Some(limit) => limit != 0 && limit < found,
        None => args.0.contains_key("limit") && found > 0,
    };
    if has_next_page && limit.is_some() {
        page.docs.pop();
    }
    let docs: Value = page.docs.into_iter().map(Value::Object).collect();
    let mut result = json!({ "docs": docs, "hasNextPage": has_next_page });
    if has_count {
        result["totalDocs"] = page.info.total_docs.into();
    }
    Ok(result)
}
