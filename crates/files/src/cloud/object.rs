use std::ops::RangeInclusive;

use async_trait::async_trait;
use cargohold_contracts::{Body, Req, Response, Result, UploadHandlerArgs};
use http::{
    HeaderMap, HeaderValue, StatusCode,
    header::{CONTENT_TYPE, ETAG, IF_NONE_MATCH},
};
use tracing::error;

use crate::serve::{Answer, change_headers, restrict_xml};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredObject {
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub headers: HeaderMap,
    pub size: u64,
}

#[async_trait]
pub trait ObjectSource: Send + Sync {
    async fn describe(&self, req: &Req, key: &str) -> Result<Option<StoredObject>>;

    async fn read(
        &self,
        req: &Req,
        key: &str,
        object: &StoredObject,
        range: Option<RangeInclusive<u64>>,
    ) -> Result<Option<Body>>;
}

pub fn header_value(text: &str) -> Result<HeaderValue> {
    let latin: Option<Vec<u8>> = text.chars().map(|char| u8::try_from(char).ok()).collect();
    let bytes = latin.unwrap_or_else(|| text.into());
    Ok(HeaderValue::from_bytes(&bytes)?)
}

fn answer(status: StatusCode, body: impl Into<Body>) -> Response {
    let mut response = Response::new(body.into());
    *response.status_mut() = status;
    response
}

pub async fn serve_object(
    source: &dyn ObjectSource,
    key: &str,
    args: &UploadHandlerArgs,
) -> Response {
    match read(source, key, args).await {
        Ok(Some(response)) => response,
        Ok(None) => answer(StatusCode::NOT_FOUND, Body::Empty),
        Err(cause) => {
            error!("Failed to read {key}: {cause:?}");
            answer(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error")
        }
    }
}

async fn read(
    source: &dyn ObjectSource,
    key: &str,
    args: &UploadHandlerArgs,
) -> Result<Option<Response>> {
    let UploadHandlerArgs { req, transform, .. } = args;
    let Some(object) = source.describe(req, key).await? else {
        return Ok(None);
    };
    let Answer {
        mut headers,
        range,
        status,
    } = Answer::to(req, object.size, *transform)?;
    let mut response = answer(status, Body::Empty);
    if status == StatusCode::RANGE_NOT_SATISFIABLE {
        *response.headers_mut() = headers;
        return Ok(Some(response));
    }
    headers.extend(object.headers.clone());
    let content_type = object.content_type.as_deref();
    let content_type = content_type.unwrap_or("application/octet-stream");
    headers.insert(CONTENT_TYPE, HeaderValue::from_str(content_type)?);
    restrict_xml(content_type, &mut headers);
    let etag = object.etag.as_deref().map(header_value).transpose()?;
    if let Some(etag) = &etag {
        headers.insert(ETAG, etag.clone());
    }
    if !transform {
        let collection = req.cms.collection(&args.collection)?;
        if let Some(upload) = collection.upload.get() {
            headers = change_headers(upload, headers);
        }
        let get = |name| req.headers.get(name).filter(|value| !value.is_empty());
        let known = get(ETAG).or_else(|| get(IF_NONE_MATCH));
        if known.is_some_and(|known| Some(known) == etag.as_ref()) {
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            *response.headers_mut() = headers;
            return Ok(Some(response));
        }
    }
    let Some(body) = source.read(req, key, &object, range).await? else {
        return Ok(None);
    };
    *response.body_mut() = body;
    *response.headers_mut() = headers;
    Ok(Some(response))
}
