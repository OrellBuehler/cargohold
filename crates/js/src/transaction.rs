use std::sync::Arc;

use cargohold_contracts::{
    Api, Cms, Context, Document, Req, RequestOptions, Result, TransactionId, User, Value,
    WITHOUT_HEADERS, db::DbContext,
};
use http::Method;

use crate::Js;

const COPIED: &str = "copied";

pub async fn init_transaction(req: &mut Req) -> Result<bool> {
    if req.transaction.is_some() {
        return Ok(false);
    }
    let transaction = req.cms.db.begin_transaction().await?;
    let is_new = transaction.is_some();
    *req = req.with(|parts| parts.transaction = transaction);
    Ok(is_new)
}

pub async fn commit_transaction(req: &mut Req) -> Result<()> {
    if let Some(id) = req.transaction.clone() {
        *req = req.with(|parts| parts.transaction = None);
        req.cms.commit_transaction(&id).await?;
    }
    Ok(())
}

pub async fn kill_transaction(req: &mut Req) -> Result<()> {
    if let Some(id) = req.transaction.clone() {
        *req = req.with(|parts| parts.transaction = None);
        let _ = req.cms.rollback_transaction(&id).await;
    }
    Ok(())
}

pub fn open_transaction(req: &Req) -> Option<TransactionId> {
    req.transaction.clone().filter(TransactionId::is_open)
}

pub async fn commit_if_open(cms: &Cms, id: Option<&TransactionId>) -> Result<()> {
    match id {
        Some(id) => cms.commit_transaction(id).await,
        None => Ok(()),
    }
}

pub async fn roll_back_if_open(cms: &Cms, id: Option<&TransactionId>) -> Result<()> {
    match id {
        Some(id) => cms.rollback_transaction(id).await,
        None => Ok(()),
    }
}

pub fn db_context(req: Option<&Req>) -> DbContext {
    match req {
        Some(req) => DbContext {
            transaction: req.transaction.clone(),
            i18n: req.i18n.clone(),
        },
        None => DbContext::default(),
    }
}

pub fn request_in(cms: &Cms, id: Option<&TransactionId>) -> Req {
    let req = cms.request(RequestOptions::default());
    req.marks.set(WITHOUT_HEADERS, true);
    req.with(|parts| parts.transaction = id.cloned())
}

pub fn request_with(req: &Req, id: Option<&TransactionId>) -> Req {
    request_copy(req).with(|parts| parts.transaction = id.cloned())
}

pub fn request_copy(req: &Req) -> Req {
    let marks = Context::default();
    marks.set(COPIED, true);
    let keeps_headers = is_plain(req) && has_headers(req);
    if !keeps_headers {
        marks.set(WITHOUT_HEADERS, true);
    }
    req.with(|parts| {
        if !keeps_headers {
            parts.headers = Arc::default();
        }
        parts.method = Method::GET;
        parts.marks = marks;
    })
}

fn is_plain(req: &Req) -> bool {
    req.api == Api::Local || req.marks.get(COPIED).is_some()
}

pub fn has_headers(req: &Req) -> bool {
    !req.headers.is_empty() || req.marks.get(WITHOUT_HEADERS).is_none()
}

pub fn method_of(req: &Req) -> Option<&str> {
    (!is_plain(req)).then(|| req.method.as_str())
}

pub fn context_of(values: Document) -> Context {
    let context = Context::default();
    context.extend(values);
    context
}

pub fn user_of(user: impl Js) -> Option<User> {
    match user.to_json() {
        Some(Value::Object(user)) => Some(user.into()),
        _ => None,
    }
}
