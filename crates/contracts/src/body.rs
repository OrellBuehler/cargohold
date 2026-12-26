use std::{fmt, future::poll_fn, path::PathBuf, pin::Pin};

use bytes::{Bytes, BytesMut};
use futures_core::Stream;
use http::{HeaderValue, StatusCode, header::CONTENT_TYPE};
use serde::Serialize;

use crate::{Error, ProviderOriginal, Result, Value, to_json};

pub type ByteStream = Pin<Box<dyn Stream<Item = Result<Bytes>> + Send>>;

pub type Response = http::Response<Body>;

#[derive(Default)]
pub enum Body {
    #[default]
    Empty,
    Bytes(Bytes),
    Stream(ByteStream),
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Bytes(bytes) => write!(f, "Bytes({})", bytes.len()),
            Self::Stream(_) => f.write_str("Stream"),
        }
    }
}

impl Body {
    pub async fn collect(self, limit: usize) -> Result<Bytes> {
        let too_large = || Error::api("Request body is too large.", StatusCode::PAYLOAD_TOO_LARGE);
        match self {
            Self::Empty => Ok(Bytes::new()),
            Self::Bytes(bytes) if bytes.len() > limit => Err(too_large()),
            Self::Bytes(bytes) => Ok(bytes),
            Self::Stream(mut stream) => {
                let mut collected = BytesMut::new();
                while let Some(chunk) = poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
                    let chunk = chunk?;
                    if collected.len() + chunk.len() > limit {
                        return Err(too_large());
                    }
                    collected.extend_from_slice(&chunk);
                }
                Ok(collected.freeze())
            }
        }
    }
}

impl From<Bytes> for Body {
    fn from(bytes: Bytes) -> Self {
        Self::Bytes(bytes)
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes.into())
    }
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Self::Bytes(text.into())
    }
}

impl From<&'static str> for Body {
    fn from(text: &'static str) -> Self {
        Self::Bytes(Bytes::from_static(text.as_bytes()))
    }
}

pub fn json_response(status: StatusCode, body: &impl Serialize) -> Result<Response> {
    let mut response = Response::new(to_json(body)?.into());
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Ok(response)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub data: Bytes,
    pub mimetype: String,
    pub name: String,
    pub size: u64,
    pub temp_file_path: Option<PathBuf>,
    pub upload_reference: Option<Value>,
    pub provider_original: Option<ProviderOriginal>,
}
