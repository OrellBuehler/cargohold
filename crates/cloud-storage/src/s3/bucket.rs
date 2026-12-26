use std::ops::RangeInclusive;

use async_trait::async_trait;
use bytes::Bytes;
use cargohold_contracts::{Body, Error, Req, Response, Result};
use cargohold_files::{Client, ObjectSource, Outbound, Payload, StoredObject};
use http::{
    HeaderMap, HeaderName, HeaderValue, Method, StatusCode,
    header::{CONTENT_LENGTH, CONTENT_TYPE, ETAG, RANGE},
};
use jiff::Timestamp;
use url::{Host, Url};

use super::{
    S3Config,
    credentials::Loader,
    sign::{Signer, UNSIGNED},
};
use crate::{
    answer::{Answer, header},
    canonical::{encode_path, encode_query, hash},
    xml,
};

pub struct Bucket {
    client: Client,
    config: S3Config,
    credentials: Loader,
    name: String,
}

pub struct Call<'a> {
    pub headers: Vec<(&'a str, String)>,
    pub key: &'a str,
    pub method: Method,
    pub payload: Payload,
    pub query: Vec<(&'a str, String)>,
}

impl<'a> Call<'a> {
    pub fn new(method: Method, key: &'a str) -> Self {
        Self {
            headers: Vec::new(),
            key,
            method,
            payload: Bytes::new().into(),
            query: Vec::new(),
        }
    }

    pub fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn query(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.query.push((name, value.into()));
        self
    }

    pub fn payload(mut self, payload: impl Into<Payload>) -> Self {
        self.payload = payload.into();
        self
    }
}

pub fn failed(answer: &Answer) -> Error {
    let text = answer.text();
    answer.error("S3", xml::text(text, "Code"), xml::text(text, "Message"))
}

fn is_host_name(bucket: &str, scheme: &str) -> bool {
    let is_allowed = |character: char| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || "-.".contains(character)
    };
    (3..=63).contains(&bucket.len())
        && bucket.chars().all(is_allowed)
        && (scheme == "http" || !bucket.contains('.'))
}

impl Bucket {
    pub fn new(name: String, config: S3Config) -> Self {
        Self {
            client: Client::default(),
            config,
            credentials: Loader::default(),
            name,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn region(&self) -> Result<String> {
        let names = ["AWS_REGION", "AWS_DEFAULT_REGION"];
        let from_env = || {
            let mut values = names.iter().filter_map(|name| std::env::var(name).ok());
            values.find(|region| !region.is_empty())
        };
        let region = self.config.region.clone().or_else(from_env);
        region.ok_or_else(|| Error::internal("The region of the S3 storage is missing."))
    }

    pub fn endpoint(&self) -> Result<String> {
        if let Some(endpoint) = &self.config.endpoint {
            return Ok(endpoint.trim_end_matches('/').into());
        }
        let region = self.region()?;
        let ending = if region.starts_with("cn-") { ".cn" } else { "" };
        Ok(format!("https://s3.{region}.amazonaws.com{ending}"))
    }

    fn url(&self, call: &Call<'_>) -> Result<Url> {
        let mut url = Url::parse(&self.endpoint()?)?;
        let mut path = url.path().trim_end_matches('/').to_owned();
        let is_host = matches!(url.host(), Some(Host::Domain(_)))
            && is_host_name(&self.name, url.scheme())
            && !self.config.force_path_style;
        if is_host {
            let host = format!("{}.{}", self.name, url.host_str().unwrap_or_default());
            url.set_host(Some(&host))?;
        } else {
            path.push('/');
            path.push_str(&self.name);
        }
        url.set_path(&format!("{path}/{}", encode_path(call.key)));
        if !call.query.is_empty() {
            let pairs = call.query.iter();
            let pairs = pairs.map(|(name, value)| ((*name).into(), value.into()));
            url.set_query(Some(&encode_query(pairs)));
        }
        Ok(url)
    }

    pub async fn send(&self, call: Call<'_>) -> Result<Response> {
        let url = self.url(&call)?;
        let region = self.region()?;
        let mut headers = HeaderMap::new();
        for (name, value) in &call.headers {
            headers.insert(HeaderName::try_from(*name)?, HeaderValue::try_from(value)?);
        }
        let content = match &call.payload {
            Payload::Bytes(bytes) => hash(bytes),
            Payload::File { .. } => UNSIGNED.into(),
        };
        let credentials = &self.credentials;
        let credentials = credentials.load(&self.config.credentials, &self.client, &region);
        let signer = Signer {
            at: Timestamp::now(),
            credentials: &credentials.await?,
            region: &region,
        };
        signer.authorize(&call.method, &url, &mut headers, &content)?;
        let outbound = Outbound {
            headers,
            method: call.method,
            payload: call.payload,
            url,
        };
        self.client.send(&outbound).await
    }

    pub async fn call(&self, call: Call<'_>) -> Result<Answer> {
        let answer = Answer::read(self.send(call).await?).await?;
        let is_failed = !answer.status.is_success() || answer.text().contains("<Error>");
        match is_failed {
            true => Err(failed(&answer)),
            false => Ok(answer),
        }
    }

    pub async fn head(&self, key: &str) -> Result<Option<HeaderMap>> {
        let response = self.send(Call::new(Method::HEAD, key)).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Ok(Some(response.into_parts().0.headers)),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }

    pub async fn presign(&self, call: Call<'_>, expires_in: u64) -> Result<Url> {
        let region = self.region()?;
        let credentials = &self.credentials;
        let credentials = credentials.load(&self.config.credentials, &self.client, &region);
        let signer = Signer {
            at: Timestamp::now(),
            credentials: &credentials.await?,
            region: &region,
        };
        let url = self.url(&call)?;
        signer.presign(&call.method, url, &call.headers, expires_in)
    }
}

pub fn size_of(headers: &HeaderMap) -> Option<u64> {
    header(headers, CONTENT_LENGTH)?.parse().ok()
}

#[async_trait]
impl ObjectSource for Bucket {
    async fn describe(&self, _req: &Req, key: &str) -> Result<Option<StoredObject>> {
        let Some(found) = self.head(key).await? else {
            return Ok(None);
        };
        let size = size_of(&found).filter(|size| *size > 0);
        Ok(Some(StoredObject {
            content_type: header(&found, CONTENT_TYPE).map(Into::into),
            etag: header(&found, ETAG).map(Into::into),
            size: size.ok_or_else(|| Error::internal(format!("{key} is empty")))?,
            ..StoredObject::default()
        }))
    }

    async fn read(
        &self,
        _req: &Req,
        key: &str,
        _object: &StoredObject,
        range: Option<RangeInclusive<u64>>,
    ) -> Result<Option<Body>> {
        let mut call = Call::new(Method::GET, key);
        if let Some(range) = range {
            let range = format!("bytes={}-{}", range.start(), range.end());
            call = call.header(RANGE.as_str(), range);
        }
        let response = self.send(call).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Ok(Some(response.into_body())),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }
}
