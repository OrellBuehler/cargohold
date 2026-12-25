use cargohold_contracts::{Req, Result};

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
