use std::sync::Arc;

use bytes::Bytes;
use cargohold_contracts::{
    Body, Document, Error, FallbackLocale, File, Locale, Req, RequestOptions, Result, UploadedFile,
    Value,
};
use http::{Method, StatusCode, header::CONTENT_TYPE};

use crate::multipart::read_form;

const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub(crate) async fn read_all(req: &Req, body: Body) -> Result<Bytes> {
    let limit = req.cms.config.upload.request_size_limit;
    let limit = limit.and_then(|limit| usize::try_from(limit).ok());
    body.collect(limit.unwrap_or(0).max(BODY_LIMIT)).await
}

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
        return Ok(with_locales(&read_multipart(req).await?));
    }
    if content_type != "application/json" {
        return Ok(req.clone());
    }
    let body = match req.body.take() {
        Body::Empty => return Ok(req.clone()),
        body => read_all(req, body).await?,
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

async fn read_multipart(req: &Req) -> Result<Req> {
    let body = req.body.take();
    if matches!(body, Body::Empty) {
        return Ok(req.clone());
    }
    let content_type = req
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let form = read_form(&req.cms.config, content_type, body).await?;
    let mut file = match form.files.get("file").map(Vec::as_slice) {
        Some([file]) => Some(Arc::new(file.clone())),
        _ => None,
    };
    if let (None, Some(instructions)) = (&file, form.file) {
        file = Some(Arc::new(read_instructions(req, &instructions).await?));
    }
    let data = form
        .payload
        .map(|payload| serde_json::from_str(&payload))
        .transpose()?;
    Ok(req.with(|parts| {
        parts.data = data.map(Arc::new);
        parts.file = file;
        parts.files = Arc::new(form.files);
    }))
}

async fn read_instructions(req: &Req, instructions: &str) -> Result<File> {
    let error = |message| Error::api(message, StatusCode::BAD_REQUEST);
    let file = serde_json::from_str(instructions);
    let file = file.map_err(|_| error("A file name is required."))?;
    let slug = req.route_params.get("collection").and_then(Value::as_str);
    let collection = slug.and_then(|slug| req.cms.config.collection(slug));
    let collection = collection
        .filter(|collection| collection.upload.is_enabled())
        .ok_or_else(|| error("Invalid upload collection."))?;
    let args = UploadedFile {
        collection: collection.clone(),
        file,
    };
    let files = &req.cms.operations.files;
    files.uploaded_file(req.clone(), args).await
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
