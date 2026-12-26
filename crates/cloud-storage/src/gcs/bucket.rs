use std::{collections::BTreeMap, ops::RangeInclusive};

use async_trait::async_trait;
use bytes::Bytes;
use cargohold_contracts::{Body, Error, FileContent, Req, Result, Value, json};
use cargohold_files::{Client, ObjectSource, Outbound, Payload, StoredObject, encode_name};
use http::{
    HeaderName, HeaderValue, Method, StatusCode,
    header::{AUTHORIZATION, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE},
};
use jiff::Timestamp;
use tracing::error;
use url::Url;

use super::{Acl, GcsConfig, credentials::Loader};
use crate::{
    answer::Answer,
    canonical::{canonical_request, encode, encode_path, encode_query, hash, hex, host, names_of},
    content::{part, size_of},
};

const ENDPOINT: &str = "https://storage.googleapis.com";
const PART: u64 = 48 * 1024 * 1024;

pub struct Bucket {
    client: Client,
    config: GcsConfig,
    credentials: Loader,
    name: String,
}

struct Call<'a> {
    headers: Vec<(HeaderName, String)>,
    method: Method,
    path: String,
    payload: Payload,
    query: Vec<(&'a str, String)>,
}

impl<'a> Call<'a> {
    fn new(method: Method, path: String) -> Self {
        Self {
            headers: Vec::new(),
            method,
            path,
            payload: Bytes::new().into(),
            query: Vec::new(),
        }
    }

    fn header(mut self, name: HeaderName, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn query(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.query.push((name, value.into()));
        self
    }

    fn json(mut self, body: &Value) -> Self {
        self.payload = body.to_string().into();
        self.header(CONTENT_TYPE, "application/json")
    }
}

#[derive(Clone, Debug)]
pub struct Object {
    pub generation: Value,
    pub name: String,
    pub size: u64,
}

fn failed(answer: &Answer) -> Error {
    let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    let error = &body["error"];
    let text = |value: &Value| value.as_str().map(Into::into);
    let code = text(&error["errors"][0]["reason"]);
    let message = text(&error["message"]).or_else(|| Some(answer.text().into()));
    answer.error("GCS", code, message)
}

fn stored(answer: Answer, is_stored: bool) -> Result<Answer> {
    if is_stored {
        return Ok(answer);
    }
    let status = answer.status;
    error!("Failed to upload to GCS: {}", failed(&answer).message);
    let message = format!("Request failed with status code {}", status.as_u16());
    Err(Error::api(message, status))
}

fn read(answer: &Answer) -> Result<Value> {
    Ok(serde_json::from_slice(&answer.body)?)
}

fn size_in(object: &Value) -> Option<u64> {
    object["size"].as_str()?.parse().ok()
}

impl Bucket {
    pub fn new(name: String, config: GcsConfig) -> Self {
        Self {
            client: Client::default(),
            credentials: Loader::new(config.credentials.clone()),
            config,
            name,
        }
    }

    fn endpoint(&self) -> &str {
        let endpoint = self.config.api_endpoint.as_deref();
        endpoint.unwrap_or(ENDPOINT).trim_end_matches('/')
    }

    pub fn public_url(&self, key: &str) -> String {
        format!("{}/{}/{}", self.endpoint(), self.name, encode_name(key))
    }

    fn object(&self, key: &str) -> String {
        format!("/storage/v1/b/{}/o/{}", encode(&self.name), encode(key))
    }

    async fn request(&self, call: Call<'_>) -> Result<cargohold_contracts::Response> {
        let mut url = Url::parse(&format!("{}{}", self.endpoint(), call.path))?;
        if !call.query.is_empty() {
            let pairs = call.query.iter();
            let pairs = pairs.map(|(name, value)| ((*name).into(), value.into()));
            url.set_query(Some(&encode_query(pairs)));
        }
        let mut outbound = Outbound::new(call.method, url);
        outbound.payload = call.payload;
        for (name, value) in call.headers {
            outbound.headers.insert(name, value.try_into()?);
        }
        self.send(outbound).await
    }

    async fn send(&self, mut outbound: Outbound) -> Result<cargohold_contracts::Response> {
        if self.config.api_endpoint.is_none() {
            let token = self.credentials.token(&self.client).await?;
            let token = HeaderValue::try_from(format!("Bearer {token}"))?;
            outbound.headers.insert(AUTHORIZATION, token);
        }
        self.client.send(&outbound).await
    }

    async fn call(&self, call: Call<'_>) -> Result<Answer> {
        let answer = Answer::read(self.request(call).await?).await?;
        match answer.status.is_success() {
            true => Ok(answer),
            false => Err(failed(&answer)),
        }
    }

    async fn find(&self, key: &str) -> Result<Option<Value>> {
        let call = Call::new(Method::GET, self.object(key));
        let answer = Answer::read(self.request(call).await?).await?;
        match answer.status {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => read(&answer).map(Some),
            _ => Err(failed(&answer)),
        }
    }

    async fn store(&self, call: Call<'_>) -> Result<Answer> {
        let answer = Answer::read(self.request(call).await?).await?;
        let is_stored = answer.status.is_success();
        stored(answer, is_stored)
    }

    pub async fn upload(&self, key: &str, content: FileContent, mime_type: &str) -> Result<()> {
        let size = size_of(&content).await?;
        let path = format!("/upload/storage/v1/b/{}/o", encode(&self.name));
        let call = Call::new(Method::POST, path).query("name", key);
        if size < PART {
            let mut call = call
                .header(CONTENT_TYPE, mime_type)
                .query("uploadType", "media");
            call.payload = part(&content, 0, size);
            return self.store(call).await.map(drop);
        }
        let call = call
            .header(HeaderName::from_static("x-upload-content-type"), mime_type)
            .query("uploadType", "resumable");
        let started = self.store(call).await?;
        let place = started.header(LOCATION);
        let place = place.ok_or_else(|| Error::internal("GCS did not name the upload"))?;
        let place = Url::parse(place)?;
        for start in (0..size).step_by(PART as usize) {
            let length = PART.min(size - start);
            let end = start + length;
            let mut outbound = Outbound::new(Method::PUT, place.clone());
            outbound.payload = part(&content, start, length);
            let range = format!("bytes {start}-{}/{size}", end - 1);
            outbound.headers.insert(CONTENT_RANGE, range.try_into()?);
            let answer = Answer::read(self.send(outbound).await?).await?;
            let is_stored = match end == size {
                true => answer.status.is_success(),
                false => answer.status == StatusCode::PERMANENT_REDIRECT,
            };
            stored(answer, is_stored)?;
        }
        Ok(())
    }

    pub async fn set_acl(&self, key: &str, acl: Acl) -> Result<()> {
        let object = self.object(key);
        let call = match acl {
            Acl::Public => Call::new(Method::POST, format!("{object}/acl"))
                .json(&json!({ "entity": "allUsers", "role": "READER" })),
            Acl::Private => Call::new(Method::PATCH, object)
                .query("predefinedAcl", "projectPrivate")
                .json(&json!({ "acl": null })),
        };
        self.call(call).await.map(drop)
    }

    pub async fn copy(&self, from: &str, to: &str, acl: Option<Acl>) -> Result<()> {
        if from == to {
            return Err(Error::internal(
                "Storage copy requires different source and destination keys",
            ));
        }
        let source = self.find(from).await?;
        let source = source.ok_or_else(|| Error::internal(format!("{from} is missing in GCS")))?;
        if self.find(to).await?.is_some() {
            let message = format!("Storage destination already exists: {to}");
            return Err(Error::api(message, StatusCode::CONFLICT).public(false));
        }
        let generation = self.rewrite(from, to).await?;
        let checked = self.finish_copy(to, acl, size_in(&source)).await;
        if checked.is_err()
            && let Err(cause) = match generation {
                Some(generation) => self.delete(to, Some(&generation)).await,
                None => Err(Error::internal(
                    "GCS copy did not return a generation for safe cleanup",
                )),
            }
        {
            let bucket = &self.name;
            error!("Failed to remove unsuccessful GCS copy at {bucket}/{to}: {cause:?}");
        }
        checked
    }

    async fn rewrite(&self, from: &str, to: &str) -> Result<Option<String>> {
        let bucket = encode(&self.name);
        let path = format!(
            "{}/rewriteTo/b/{bucket}/o/{}",
            self.object(from),
            encode(to)
        );
        let mut token = None;
        loop {
            let mut call = Call::new(Method::POST, path.clone())
                .query("ifGenerationMatch", "0")
                .json(&json!({}));
            if let Some(token) = token {
                call = call.query("rewriteToken", token);
            }
            let answer = read(&self.call(call).await?)?;
            token = answer["rewriteToken"].as_str().map(str::to_owned);
            if token.is_none() {
                let generation = answer["resource"]["generation"].as_str();
                return Ok(generation.map(Into::into));
            }
        }
    }

    async fn finish_copy(&self, key: &str, acl: Option<Acl>, size: Option<u64>) -> Result<()> {
        if let Some(acl) = acl {
            self.set_acl(key, acl).await?;
        }
        let copied = self.find(key).await?;
        match copied.is_some_and(|copied| size_in(&copied) == size) {
            true => Ok(()),
            false => Err(Error::internal(format!(
                "Copied GCS object is not readable at its expected length: {key}"
            ))),
        }
    }

    pub async fn delete(&self, key: &str, generation: Option<&str>) -> Result<()> {
        let mut call = Call::new(Method::DELETE, self.object(key));
        if let Some(generation) = generation {
            call = call.query("generation", generation);
        }
        let answer = Answer::read(self.request(call).await?).await?;
        match answer.status.is_success() || answer.status == StatusCode::NOT_FOUND {
            true => Ok(()),
            false => Err(failed(&answer)),
        }
    }

    fn list_call(&self, folder: &str) -> Call<'static> {
        let path = format!("/storage/v1/b/{}/o", encode(&self.name));
        Call::new(Method::GET, path).query("prefix", folder)
    }

    pub async fn check(&self, folder: &str) -> Result<()> {
        let call = self.list_call(folder).query("maxResults", "1");
        let answer = Answer::read(self.request(call).await?).await?;
        match answer.status.is_success() {
            true => Ok(()),
            false => Err(answer.rejection(failed(&answer))),
        }
    }

    pub async fn list(&self, folder: &str) -> Result<Vec<Object>> {
        let mut objects = Vec::new();
        let mut token = None;
        loop {
            let mut call = self.list_call(folder);
            if let Some(token) = token {
                call = call.query("pageToken", token);
            }
            let page = read(&self.call(call).await?)?;
            for object in page["items"].as_array().into_iter().flatten() {
                objects.push(Object {
                    generation: object["generation"].clone(),
                    name: object["name"].as_str().unwrap_or_default().into(),
                    size: size_in(object).unwrap_or_default(),
                });
            }
            token = page["nextPageToken"].as_str().map(str::to_owned);
            if token.is_none() {
                return Ok(objects);
            }
        }
    }

    pub async fn compose(
        &self,
        sources: &[Object],
        key: &str,
        content_type: Option<&str>,
    ) -> Result<Object> {
        let sources = sources.iter();
        let sources: Vec<_> = sources
            .map(|source| json!({ "name": source.name, "generation": source.generation }))
            .collect();
        let call = Call::new(Method::POST, format!("{}/compose", self.object(key)))
            .query("ifGenerationMatch", "0")
            .json(&json!({
                "destination": { "contentType": content_type },
                "sourceObjects": sources,
            }));
        let composed = read(&self.call(call).await?)?;
        Ok(Object {
            generation: composed["generation"].clone(),
            name: key.into(),
            size: size_in(&composed).unwrap_or_default(),
        })
    }

    pub async fn size(&self, key: &str) -> Result<Option<u64>> {
        let found = self.find(key).await?;
        Ok(found.map(|found| size_in(&found).unwrap_or_default()))
    }

    pub async fn presign(
        &self,
        key: &str,
        headers: &[(&str, &str)],
        expires_in: u64,
    ) -> Result<Url> {
        let now = Timestamp::now();
        self.presign_at(now, key, headers, expires_in).await
    }

    pub async fn presign_at(
        &self,
        now: Timestamp,
        key: &str,
        headers: &[(&str, &str)],
        expires_in: u64,
    ) -> Result<Url> {
        let address = format!("{}/{}/{}", self.endpoint(), self.name, encode_path(key));
        let mut url = Url::parse(&address)?;
        let headers = headers.iter();
        let mut signed: BTreeMap<_, _> = headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        signed.insert("host".into(), host(&url).into());
        let time = now.strftime("%Y%m%dT%H%M%SZ").to_string();
        let scope = format!("{}/auto/storage/goog4_request", now.strftime("%Y%m%d"));
        let signer = self.credentials.signer(&self.client).await?;
        let query = encode_query([
            ("X-Goog-Algorithm".into(), "GOOG4-RSA-SHA256".into()),
            (
                "X-Goog-Credential".into(),
                format!("{}/{scope}", signer.email()).into(),
            ),
            ("X-Goog-Date".into(), time.as_str().into()),
            ("X-Goog-Expires".into(), expires_in.to_string().into()),
            ("X-Goog-SignedHeaders".into(), names_of(&signed).into()),
        ]);
        url.set_query(Some(&query));
        let request = canonical_request(&Method::PUT, &url, &signed, "UNSIGNED-PAYLOAD");
        let hash = hash(request.as_bytes());
        let text = format!("GOOG4-RSA-SHA256\n{time}\n{scope}\n{hash}");
        let signature = hex(&signer.sign(&self.client, text.as_bytes()).await?);
        url.set_query(Some(&format!("{query}&X-Goog-Signature={signature}")));
        Ok(url)
    }
}

#[async_trait]
impl ObjectSource for Bucket {
    async fn describe(&self, _req: &Req, key: &str) -> Result<Option<StoredObject>> {
        let Some(found) = self.find(key).await? else {
            return Ok(None);
        };
        let text = |name: &str| found[name].as_str().map(Into::into);
        let size = size_in(&found);
        Ok(Some(StoredObject {
            content_type: text("contentType"),
            etag: text("etag"),
            size: size.ok_or_else(|| Error::internal(format!("The size of {key} is unknown")))?,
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
        let mut call = Call::new(Method::GET, self.object(key)).query("alt", "media");
        if let Some(range) = range {
            let range = format!("bytes={}-{}", range.start(), range.end());
            call = call.header(RANGE, range);
        }
        let response = self.request(call).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Ok(Some(response.into_body())),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }
}
