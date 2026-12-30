use std::sync::Arc;

use cargohold_contracts::{Cms, Req, RequestOptions, Result, TransactionId};
use http::Method;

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

pub fn request_in(cms: &Cms, id: Option<&TransactionId>) -> Req {
    let req = cms.request(RequestOptions::default());
    req.with(|parts| parts.transaction = id.cloned())
}

pub fn request_with(req: &Req, id: Option<&TransactionId>) -> Req {
    req.with(|parts| {
        parts.transaction = id.cloned();
        parts.headers = Arc::default();
        parts.method = Method::GET;
    })
}
