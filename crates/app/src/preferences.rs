use cargohold_contracts::{
    Body, Document, Endpoint, Error, Req, Response, Result, User, Value, Where,
    db::{DbContext, DeleteOne, Find, Upsert},
    document, field, json, json_response,
};
use cargohold_fields::js::is_truthy;
use http::StatusCode;

use crate::system::PREFERENCES;

const BODY_LIMIT: usize = 64 * 1024 * 1024;

fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

fn key(req: &Req) -> Value {
    req.route_params.get("key").cloned().unwrap_or_default()
}

fn own(req: &Req, user: &User) -> Where {
    let id = user.get("id").cloned().unwrap_or_default();
    Where::all_of([
        field("key").equals(key(req)),
        field("user.value").equals(id),
        field("user.relationTo").equals(user.collection()),
    ])
}

fn signed_in(req: &Req) -> Result<&User> {
    req.user
        .as_ref()
        .ok_or_else(|| Error::unauthorized(&req.i18n))
}

fn answer(req: &Req, mut body: Document, message: &str) -> Result<Response> {
    body.insert("message".into(), req.t(message).into());
    json_response(StatusCode::OK, &body)
}

async fn find(req: Req) -> Result<Response> {
    let found = match &req.user {
        Some(user) => {
            let find = Find::new(PREFERENCES)
                .limit(1)
                .pagination(false)
                .sort("-updatedAt")
                .filter(own(&req, user));
            let found = req.cms.db.find(&context(&req), find).await?;
            found.docs.into_iter().next()
        }
        None => None,
    };
    match found {
        Some(preference) => json_response(StatusCode::OK, &preference),
        None => answer(&req, document! { "value": null }, "general:notFound"),
    }
}

async fn sent(req: &Req) -> Result<Value> {
    if let Some(data) = &req.data {
        return Ok(Value::clone(data));
    }
    let body = match req.body.take() {
        Body::Empty => return Ok(Value::Null),
        body => body.collect(BODY_LIMIT).await?,
    };
    Ok(serde_json::from_slice(&body).unwrap_or_else(|_| json!({})))
}

async fn update(req: Req) -> Result<Response> {
    let user = signed_in(&req)?;
    let mut data = sent(&req).await?;
    let value = match data.get_mut("value") {
        Some(value) if is_truthy(Some(value)) => value.take(),
        _ => data,
    };
    let preference = document! {
        "key": key(&req),
        "user": { "relationTo": user.collection(), "value": user.get("id") },
        "value": value,
    };
    let upsert = Upsert::new(PREFERENCES, preference).filter(own(&req, user));
    let doc = req.cms.db.upsert(&context(&req), upsert).await?;
    let body = document! { "doc": doc };
    answer(&req, body, "general:updatedSuccessfully")
}

async fn delete(req: Req) -> Result<Response> {
    let user = signed_in(&req)?;
    let delete = DeleteOne::new(PREFERENCES).filter(own(&req, user));
    let deleted = req.cms.db.delete_one(&context(&req), delete).await?;
    let deleted = deleted.ok_or_else(|| Error::not_found(&req.i18n))?;
    answer(&req, deleted, "general:deletedSuccessfully")
}

pub(crate) fn endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::get("/:key", find),
        Endpoint::delete("/:key", delete),
        Endpoint::post("/:key", update),
    ]
}
