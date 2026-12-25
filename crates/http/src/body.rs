use std::sync::Arc;

use cargohold_contracts::{
    Body, Document, Error, FallbackLocale, Locale, Req, RequestOptions, Result, Value,
};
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
    let body = match req.body.take() {
        Body::Empty => return Ok(req.clone()),
        body => body.collect(BODY_LIMIT).await?,
    };
    let data = if body.is_empty() {
        Value::Object(Document::new())
    } else {
        parse_json(&body)?
    };
    Ok(with_locales(
        &req.with(|parts| parts.data = Some(Arc::new(data))),
    ))
}

pub(crate) fn parse_json(body: &[u8]) -> Result<Value> {
    serde_json::from_slice(body).map_err(|_| Error::api("Invalid JSON", StatusCode::BAD_REQUEST))
}

fn with_locales(req: &Req) -> Req {
    let (Some(localization), Some(data)) = (&req.cms.config.localization, &req.data) else {
        return req.clone();
    };
    let text = |name: &str| {
        data.get(name)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    let is_open = !localization.fallback && !req.query.contains_key("locale");
    let locale = text("locale").filter(|_| is_open).map(Locale::from);
    let fallback_locale = text("fallbackLocale")
        .or_else(|| text("fallback-locale"))
        .filter(|_| req.fallback_locale == Some(FallbackLocale::Disabled))
        .map(FallbackLocale::from);
    if locale.is_none() && fallback_locale.is_none() {
        return req.clone();
    }
    let fallback_locale = fallback_locale.or_else(|| req.fallback_locale.clone());
    req.cms.request(RequestOptions {
        req: Some(req.clone()),
        locale,
        fallback_locale,
        ..RequestOptions::default()
    })
}
