use std::{ops::RangeInclusive, sync::Arc};

use async_trait::async_trait;
use bytes::Bytes;
use cargohold_contracts::{Body, Error, FileContent, Req, Response, Result, Value, json};
use cargohold_files::{
    Client, ObjectSource, Outbound, Payload, StoredObject, encode_name, header_value,
};
use http::{
    HeaderMap, HeaderValue, Method,
    header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, LAST_MODIFIED, PRAGMA, RANGE},
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    answer::{Answer, header},
    canonical::{encode, encode_query},
    content::{Piece, in_pieces, part, size_of},
};

pub const API_VERSION: &str = "12";
const IN_PARTS_FROM: u64 = 50 * 1024 * 1024;
const LONGEST_PATH: usize = 950;
const PART: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct Store {
    pub api_url: String,
    pub base_url: String,
    pub client: Arc<Client>,
    pub max_age: u64,
    pub token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blob {
    #[serde(default)]
    pub cache_control: String,
    #[serde(default)]
    pub content_disposition: String,
    #[serde(default)]
    pub content_type: String,
    pub size: u64,
    pub uploaded_at: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct Stored {
    #[serde(default)]
    pub etag: String,
    pub pathname: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub etag: String,
    pub part_number: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    pub key: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    pub upload_id: String,
}

impl Parts {
    pub fn has(&self, number: u64) -> bool {
        self.parts.iter().any(|part| part.part_number == number)
    }
}

#[derive(Deserialize)]
struct Etag {
    etag: String,
}

#[derive(Debug, Deserialize)]
pub struct Listed {
    pub pathname: String,
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub blobs: Vec<Listed>,
    pub cursor: Option<String>,
    #[serde(default)]
    pub has_more: bool,
}

pub struct Put<'a> {
    pub allow_overwrite: bool,
    pub content_type: &'a str,
    pub max_age: u64,
    pub pathname: &'a str,
}

pub struct Call {
    headers: Vec<(&'static str, String)>,
    method: Method,
    path: &'static str,
    payload: Payload,
    query: Vec<(&'static str, String)>,
}

impl Call {
    fn new(method: Method, path: &'static str) -> Self {
        Self {
            headers: Vec::new(),
            method,
            path,
            payload: Bytes::new().into(),
            query: Vec::new(),
        }
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn json(mut self, body: &Value) -> Self {
        self.payload = body.to_string().into();
        self.header("content-type", "application/json")
    }

    fn payload(mut self, payload: Payload) -> Self {
        self.payload = payload;
        self
    }

    fn query(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.query.push((name, value.into()));
        self
    }
}

impl Put<'_> {
    fn call(&self, method: Method, path: &'static str) -> Call {
        let mut call = Call::new(method, path)
            .query("pathname", self.pathname)
            .header("x-vercel-blob-access", "public")
            .header("x-add-random-suffix", "0")
            .header(
                "x-allow-overwrite",
                if self.allow_overwrite { "1" } else { "0" },
            )
            .header("x-cache-control-max-age", self.max_age.to_string());
        if !self.content_type.is_empty() {
            call = call.header("x-content-type", self.content_type);
        }
        call
    }

    fn parts_call(&self, action: &str) -> Call {
        let call = self.call(Method::POST, "/mpu");
        call.header("x-mpu-action", action)
    }

    fn call_for(&self, action: &str, parts: &Parts) -> Call {
        self.parts_call(action)
            .header("x-mpu-key", encode(&parts.key))
            .header("x-mpu-upload-id", parts.upload_id.as_str())
    }

    pub fn part_call(&self, parts: &Parts, number: u64) -> Call {
        self.call_for("upload", parts)
            .header("x-mpu-part-number", number.to_string())
    }
}

fn code_of(answer: &Answer) -> (Option<String>, Option<String>) {
    let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    let text = |name: &str| body["error"][name].as_str().map(Into::into);
    (text("code"), text("message"))
}

fn read<T: for<'a> Deserialize<'a>>(answer: &Answer) -> Result<T> {
    Ok(serde_json::from_slice(&answer.body)?)
}

fn check_path(pathname: &str) -> Result<()> {
    if pathname.len() > LONGEST_PATH {
        let message = format!("pathname is too long, maximum length is {LONGEST_PATH}");
        return Err(Error::internal(message));
    }
    match pathname.contains("//") {
        true => Err(Error::internal("pathname cannot contain \"//\"")),
        false => Ok(()),
    }
}

impl Store {
    pub fn url_of(&self, key: &str) -> String {
        let path = match key.rsplit_once('/') {
            Some((folder, name)) => format!("{folder}/{}", encode_name(name)),
            None => encode_name(key),
        };
        format!("{}/{path}", self.base_url)
    }

    async fn call(&self, call: Call) -> Result<Answer> {
        let answer = self.send(call).await?;
        match answer.status.is_success() {
            true => Ok(answer),
            false => Err(failed(&answer)),
        }
    }

    async fn send(&self, call: Call) -> Result<Answer> {
        let mut url = Url::parse(&format!("{}{}", self.api_url, call.path))?;
        if !call.query.is_empty() {
            let pairs = call.query.into_iter();
            let pairs = pairs.map(|(name, value)| (name.into(), value.into()));
            url.set_query(Some(&encode_query(pairs)));
        }
        let mut outbound = Outbound::new(call.method, url);
        outbound.payload = call.payload;
        let headers = &mut outbound.headers;
        let token = format!("Bearer {}", self.token);
        headers.insert(AUTHORIZATION, token.try_into()?);
        headers.insert("x-api-version", HeaderValue::from_static(API_VERSION));
        for (name, value) in call.headers {
            headers.insert(name, value.try_into()?);
        }
        Answer::read(self.client.send(&outbound).await?).await
    }

    pub async fn find(&self, place: &str) -> Result<Option<Blob>> {
        let call = Call::new(Method::GET, "").query("url", place);
        let answer = self.send(call).await?;
        if answer.status.is_success() {
            return read(&answer).map(Some);
        }
        match code_of(&answer).0.as_deref() {
            Some("not_found") => Ok(None),
            _ => Err(failed(&answer)),
        }
    }

    pub async fn put(&self, put: &Put<'_>, content: FileContent) -> Result<Stored> {
        check_path(put.pathname)?;
        let size = size_of(&content).await?;
        if size >= IN_PARTS_FROM {
            return self.put_in_parts(put, content, size).await;
        }
        let call = put.call(Method::PUT, "/").payload(part(&content, 0, size));
        read(&self.call(call).await?)
    }

    async fn put_in_parts(&self, put: &Put<'_>, content: FileContent, size: u64) -> Result<Stored> {
        let mut parts = self.start_parts(put).await?;
        let stored = in_pieces(size, PART, |piece| {
            let Piece {
                length,
                number,
                start,
            } = piece;
            let (call, store) = (put.part_call(&parts, number), self.clone());
            let payload = part(&content, start, length);
            async move { store.put_part(call, number, payload).await }
        });
        parts.parts = stored.await?;
        self.join_parts(put, &parts).await
    }

    pub async fn start_parts(&self, put: &Put<'_>) -> Result<Parts> {
        read(&self.call(put.parts_call("create")).await?)
    }

    pub async fn put_part(
        &self,
        call: Call,
        number: u64,
        payload: impl Into<Payload>,
    ) -> Result<Part> {
        let call = call.payload(payload.into());
        let Etag { etag } = read(&self.call(call).await?)?;
        Ok(Part {
            etag,
            part_number: number,
        })
    }

    pub async fn join_parts(&self, put: &Put<'_>, parts: &Parts) -> Result<Stored> {
        let mut sorted = parts.parts.clone();
        sorted.sort_by_key(|part| part.part_number);
        let call = put.call_for("complete", parts);
        read(&self.call(call.json(&json!(sorted))).await?)
    }

    pub async fn list(
        &self,
        folder: &str,
        limit: Option<u64>,
        cursor: Option<String>,
    ) -> Result<Page> {
        let mut call = Call::new(Method::GET, "").query("prefix", folder);
        if let Some(limit) = limit {
            call = call.query("limit", limit.to_string());
        }
        if let Some(cursor) = cursor {
            call = call.query("cursor", cursor);
        }
        read(&self.call(call).await?)
    }

    pub async fn list_all(&self, folder: &str) -> Result<Vec<Listed>> {
        let mut blobs = Vec::new();
        let mut cursor = None;
        loop {
            let page = self.list(folder, None, cursor).await?;
            blobs.extend(page.blobs);
            cursor = page.cursor.filter(|_| page.has_more);
            if cursor.is_none() {
                return Ok(blobs);
            }
        }
    }

    pub async fn copy(&self, from: &str, put: &Put<'_>) -> Result<Stored> {
        check_path(put.pathname)?;
        let call = put.call(Method::PUT, "/").query("fromUrl", from);
        read(&self.call(call).await?)
    }

    pub async fn delete(&self, place: &str, etag: Option<&str>) -> Result<()> {
        let mut call = Call::new(Method::POST, "/delete").json(&json!({ "urls": [place] }));
        if let Some(etag) = etag {
            call = call.header("x-if-match", etag);
        }
        self.call(call).await.map(drop)
    }

    pub async fn delete_all(&self, places: &[&str]) -> Result<()> {
        let call = Call::new(Method::POST, "/delete").json(&json!({ "urls": places }));
        self.call(call).await.map(drop)
    }

    pub async fn download(&self, url: Url, range: Option<String>) -> Result<Response> {
        let mut outbound = Outbound::new(Method::GET, url);
        let headers = &mut outbound.headers;
        let fresh = "no-store, no-cache, must-revalidate";
        headers.insert(CACHE_CONTROL, HeaderValue::from_static(fresh));
        headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
        if let Some(range) = range {
            headers.insert(RANGE, range.try_into()?);
        }
        self.client.send(&outbound).await
    }
}

fn failed(answer: &Answer) -> Error {
    let (code, message) = code_of(answer);
    answer.error("Vercel Blob", code, message)
}

fn time(blob: &Blob) -> Result<String> {
    let time: Timestamp = blob.uploaded_at.parse()?;
    Ok(format!("{time:.3}"))
}

#[async_trait]
impl ObjectSource for Store {
    async fn describe(&self, _req: &Req, key: &str) -> Result<Option<StoredObject>> {
        let Some(blob) = self.find(&self.url_of(key)).await? else {
            return Ok(None);
        };
        let url = self.url_of(key);
        let path = url.strip_prefix(&format!("{}/", self.base_url));
        let time = time(&blob)?;
        let mut headers = HeaderMap::new();
        let cache = format!("public, max-age={}", self.max_age);
        headers.insert(CACHE_CONTROL, cache.try_into()?);
        let disposition = header_value(&blob.content_disposition)?;
        headers.insert(CONTENT_DISPOSITION, disposition);
        headers.insert(LAST_MODIFIED, time.as_str().try_into()?);
        Ok(Some(StoredObject {
            etag: Some(format!("\"{}-{}\"", path.unwrap_or_default(), time)),
            content_type: Some(blob.content_type),
            headers,
            size: blob.size,
        }))
    }

    async fn read(
        &self,
        _req: &Req,
        key: &str,
        object: &StoredObject,
        range: Option<RangeInclusive<u64>>,
    ) -> Result<Option<Body>> {
        let mut url = Url::parse(&self.url_of(key))?;
        url.set_query(header(&object.headers, LAST_MODIFIED));
        let range = range.map(|range| format!("bytes={}-{}", range.start(), range.end()));
        let response = self.download(url, range).await?;
        match response.status() {
            status if status.is_success() => Ok(Some(response.into_body())),
            http::StatusCode::NOT_FOUND => Ok(None),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }
}
