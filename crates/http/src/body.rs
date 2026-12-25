use std::sync::Arc;

use cargohold_contracts::{Error, Req, Result, Value};
use http::{Method, StatusCode, header::CONTENT_TYPE};

pub(crate) const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub(crate) fn content_type(headers: &http::HeaderMap) -> &str {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
}

pub async fn read_data(req: &Req) -> Result<Req> {
    if ![Method::PATCH, Method::POST, Method::PUT].contains(&req.method) {
        return Ok(req.clone());
    }
    let content_type = content_type(&req.headers);
    if content_type.contains("multipart/") {
        return Err(Error::not_implemented("multipart form data"));
    }
    if content_type != "application/json" {
        return Ok(req.clone());
    }
    let body = req.body.take().collect(BODY_LIMIT).await?;
    let data: Value = if body.is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| Error::api("Invalid JSON", StatusCode::BAD_REQUEST))?
    };
    Ok(req.with(|parts| parts.data = Some(Arc::new(data))))
}
