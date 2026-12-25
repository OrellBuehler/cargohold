use cargohold_contracts::{Req, Result, Value};

const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub async fn read_json(req: &Req) -> Result<Value> {
    let limit = req.cms.config.upload.request_size_limit;
    let limit = limit.and_then(|limit| usize::try_from(limit).ok());
    let limit = limit.unwrap_or(0).max(BODY_LIMIT);
    let body = req.body.take().collect(limit).await?;
    Ok(serde_json::from_slice(&body)?)
}
