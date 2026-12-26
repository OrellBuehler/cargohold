use bytes::Bytes;
use cargohold_contracts::{Req, Result, Value};

use crate::syntax::json_of;

const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub async fn read_json(req: &Req) -> Result<Value> {
    json_of(&read(req).await?)
}

pub async fn read_text(req: &Req) -> Result<String> {
    Ok(String::from_utf8_lossy(&read(req).await?).into_owned())
}

pub(crate) async fn read(req: &Req) -> Result<Bytes> {
    let limit = req.cms.config.upload.request_size_limit;
    let limit = limit.and_then(|limit| usize::try_from(limit).ok());
    let limit = limit.unwrap_or(0).max(BODY_LIMIT);
    req.body.take().collect(limit).await
}
