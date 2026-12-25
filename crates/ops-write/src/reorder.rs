use std::{collections::BTreeMap, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Endpoint, Error, Find, FindById, Id, Req, Response, Result, Select,
    UpdateById, Value, Where, db, field, json, json_response,
};
use cargohold_fields::{OrderFields, join_scope, keys_between};
use cargohold_versions::{has_drafts, latest_version};
use http::StatusCode;

use crate::{Collection, access_filter, delete::locale};

const BODY_LIMIT: usize = 10 * 1024 * 1024;

pub fn reorder_endpoint(fields: BTreeMap<String, OrderFields>) -> Endpoint {
    let fields = Arc::new(fields);
    Endpoint::post("/reorder", move |req: Req| {
        let fields = fields.clone();
        async move { reorder(req, &fields).await }
    })
}

fn refuse(message: impl Into<String>) -> Result<Response> {
    let message: String = message.into();
    json_response(StatusCode::BAD_REQUEST, &json!({ "error": message }))
}

struct Order {
    req: Req,
    collection: Collection,
    name: String,
    scope: Where,
}

async fn reorder(req: Req, fields: &BTreeMap<String, OrderFields>) -> Result<Response> {
    let body = req.body.take().collect(BODY_LIMIT).await?;
    let body: Value = serde_json::from_slice(&body)
        .map_err(|_| Error::api("Invalid JSON", StatusCode::BAD_REQUEST))?;
    let ids = body["docsToMove"].as_array().map(|ids| {
        let ids = ids.iter().map(Id::from_value);
        ids.collect::<Option<Vec<_>>>().unwrap_or_default()
    });
    let Some(ids) = ids.filter(|ids| !ids.is_empty()) else {
        return refuse("docsToMove must be a non-empty array");
    };
    let is_greater = match body["newKeyWillBe"].as_str() {
        Some("greater") => true,
        Some("less") => false,
        _ => return refuse(r#"newKeyWillBe must be "greater" or "less""#),
    };
    let slug = body["collectionSlug"].as_str().unwrap_or("undefined");
    let Ok(collection) = req.cms.collection(slug).cloned() else {
        return refuse(format!("Collection {slug} not found"));
    };
    let Some(name) = body["orderableFieldName"].as_str() else {
        return refuse("orderableFieldName must be a string");
    };
    let mut known = fields.get(slug).into_iter().flatten();
    let Some((_, join_path)) = known.find(|(known, _)| known == name) else {
        return refuse(format!("{name} is not configured for ordering"));
    };
    let target = &body["target"];
    let (true, target_id) = (target.is_object(), Id::from_value(&target["id"])) else {
        return refuse("target must be an object with id");
    };

    let mut order = Order {
        req,
        collection,
        name: name.into(),
        scope: Where::default(),
    };
    let mut target_doc = None;
    if let Some(id) = &target_id
        && (join_path.is_some() || target["key"] == "pending")
    {
        target_doc = order.target(id, join_path.as_deref()).await?;
    }
    if let (Some(path), Some(doc)) = (join_path, &target_doc) {
        order.scope = join_scope(path, doc.at(path)).unwrap_or_default();
    }

    let key = match &target["key"] {
        Value::Null | Value::Bool(false) => None,
        Value::String(key) => Some(key.as_str()).filter(|key| !key.is_empty()),
        _ => return refuse("target must be an object with id"),
    };
    let Some(key) = key else {
        order.fill().await?;
        let body = json!({ "message": "initial migration", "success": true });
        return json_response(StatusCode::OK, &body);
    };
    if target_id.is_none() {
        return refuse("target must be an object with id");
    }
    let key = match key {
        "pending" => target_doc.as_ref().and_then(|doc| doc.text(name)),
        key => Some(key),
    };
    let keys = order.keys(key, is_greater, ids.len()).await?;
    let moves: Vec<_> = ids.into_iter().zip(&keys).collect();
    for (id, key) in &moves {
        let data = [(name.into(), key.as_str().into())].into_iter().collect();
        order.check_access(&order.req, id, &data).await?;
    }
    for (id, key) in moves {
        order.move_to(id, key).await?;
    }
    json_response(
        StatusCode::OK,
        &json!({ "orderValues": keys, "success": true }),
    )
}

impl Order {
    async fn target(&self, id: &Id, join_path: Option<&str>) -> Result<Option<Document>> {
        let paths = join_path.into_iter().chain([self.name.as_str()]);
        let find = FindById::new(self.collection.slug.as_str(), id.clone())
            .depth(0)
            .override_access(true)
            .select(Select::include(paths));
        let read = &self.req.cms.operations.read;
        read.find_by_id(self.req.clone(), find).await
    }

    fn find(&self, filter: Where) -> Find {
        Find::new(self.collection.slug.as_str())
            .depth(0)
            .filter(filter.and(self.scope.clone()))
            .override_access(true)
            .pagination(false)
            .select(Select::include([self.name.as_str()]))
    }

    async fn check_access(&self, req: &Req, id: &Id, data: &Document) -> Result<()> {
        let rule = self.collection.access.update.as_ref();
        if rule.is_none() {
            return Ok(());
        }
        let access = access_filter(req, &self.collection, rule, Some(id), Some(data)).await?;
        if let Some(access) = access
            && self.stored(req, id, access).await?.is_none()
        {
            return Err(Error::forbidden(&req.i18n));
        }
        Ok(())
    }

    async fn stored(&self, req: &Req, id: &Id, filter: Where) -> Result<Option<Document>> {
        let found = db::FindOne {
            locale: locale(req),
            filter: field("id").equals(id.clone()).and(filter),
            ..db::FindOne::new(self.collection.slug.as_str())
        };
        latest_version(req, &self.collection, id, found).await
    }

    fn update(&self, id: Id, data: Document) -> UpdateById {
        UpdateById::new(self.collection.slug.as_str(), id, data).depth(0)
    }

    async fn fill(&self) -> Result<()> {
        let find = self.find(field(self.name.as_str()).exists(false)).limit(0);
        let operations = &self.req.cms.operations;
        let docs = operations.read.find(self.req.clone(), find).await?.docs;
        let ids: Vec<_> = docs.iter().filter_map(DocumentExt::id).collect();
        self.req
            .transaction(async |req| {
                if req.transaction.is_none() {
                    for id in &ids {
                        self.check_access(&req, id, &Document::new()).await?;
                    }
                }
                for id in ids {
                    let update = self.update(id, Document::new());
                    operations.write.update_by_id(req.clone(), update).await?;
                }
                Ok(())
            })
            .await
    }

    async fn keys(&self, key: Option<&str>, is_greater: bool, count: usize) -> Result<Vec<String>> {
        let mut neighbour = None;
        if let Some(key) = key {
            let name = field(self.name.as_str());
            let (filter, sort) = match is_greater {
                true => (name.greater_than(key), self.name.clone()),
                false => (name.less_than(key), format!("-{}", self.name)),
            };
            let find = self.find(filter).limit(1).sort(sort.as_str());
            let read = &self.req.cms.operations.read;
            let docs = read.find(self.req.clone(), find).await?.docs;
            let found = docs.first().and_then(|doc| doc.text(&self.name));
            neighbour = found.filter(|key| !key.is_empty()).map(String::from);
        }
        let neighbour = neighbour.as_deref();
        match is_greater {
            true => keys_between(key, neighbour, count),
            false => keys_between(neighbour, key, count),
        }
    }

    async fn move_to(&self, id: Id, key: &str) -> Result<()> {
        let mut is_draft = false;
        if has_drafts(&self.collection) {
            let latest = self.stored(&self.req, &id, Where::default()).await?;
            is_draft = latest.is_some_and(|doc| doc.text("_status") == Some("draft"));
        }
        let data = [(self.name.clone(), key.into())].into_iter().collect();
        let update = self.update(id, data).draft(is_draft);
        let write = &self.req.cms.operations.write;
        write.update_by_id(self.req.clone(), update).await?;
        Ok(())
    }
}
