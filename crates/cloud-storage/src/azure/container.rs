use std::{ops::RangeInclusive, sync::Arc};

use async_trait::async_trait;
use base64::{Engine, prelude::BASE64_STANDARD};
use bytes::Bytes;
use cargohold_contracts::{Body, Error, FileContent, Req, Response, Result};
use cargohold_files::{Client, ObjectSource, Outbound, Payload, StoredObject};
use http::{HeaderMap, HeaderName, Method, StatusCode, header::*};
use jiff::{SignedDuration, Timestamp};
use url::Url;

use super::{
    ContainerAccess,
    account::{Access, Account},
};
use crate::{
    answer::{Answer, header},
    canonical::{encode, encode_path, encode_query},
    content::{Piece, in_pieces, part, size_of},
    xml::{self, escape},
};

const AT_ONCE: u64 = 50 * 1024 * 1024;
const PIECE: u64 = 16 * 1024 * 1024;
const MOST_PIECES: u64 = 50_000;
const UPLOAD_LIFETIME: SignedDuration = SignedDuration::from_hours(3);
const VERSION: &str = "2023-11-03";

pub struct Container {
    client: Client,
    connection: String,
    pub name: String,
}

pub struct Call<'a> {
    pub headers: Vec<(&'a str, String)>,
    key: &'a str,
    method: Method,
    payload: Payload,
    query: Vec<(&'a str, String)>,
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

fn failed(answer: &Answer) -> Error {
    let code = answer.header("x-ms-error-code").map(Into::into);
    let code = code.or_else(|| xml::text(answer.text(), "Code"));
    answer.error("Azure", code, xml::text(answer.text(), "Message"))
}

pub fn length_in(headers: &HeaderMap) -> Option<u64> {
    header(headers, CONTENT_LENGTH)?.parse().ok()
}

pub fn piece_for(size: u64) -> u64 {
    PIECE.max(size.div_ceil(MOST_PIECES))
}

fn id_of(number: u64) -> String {
    BASE64_STANDARD.encode(format!("{number:08}"))
}

impl Container {
    pub fn new(name: String, connection: String) -> Self {
        Self {
            client: Client::default(),
            connection,
            name,
        }
    }

    fn url(&self, account: &Account, key: &str) -> Result<Url> {
        let mut url = format!("{}/{}", account.endpoint, encode(&self.name));
        if !key.is_empty() {
            url = format!("{url}/{}", encode_path(key));
        }
        Ok(Url::parse(&url)?)
    }

    async fn send(&self, call: Call<'_>) -> Result<Response> {
        let account = Account::read(&self.connection)?;
        let mut url = self.url(&account, call.key)?;
        let query = call.query.iter();
        let mut query = encode_query(query.map(|(name, value)| ((*name).into(), value.into())));
        if let Access::Signature(signature) = &account.access {
            let separator = if query.is_empty() { "" } else { "&" };
            query = format!("{query}{separator}{signature}");
        }
        url.set_query(Some(&*query).filter(|query| !query.is_empty()));
        let mut outbound = Outbound::new(call.method, url);
        let now = Timestamp::now();
        let own = [
            (
                "x-ms-date",
                now.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            ),
            ("x-ms-version", VERSION.into()),
        ];
        for (name, value) in call.headers.into_iter().chain(own) {
            let name = HeaderName::try_from(name)?;
            outbound.headers.insert(name, value.try_into()?);
        }
        if let Access::Key(key) = &account.access {
            let length = call.payload.length();
            key.authorize(
                &outbound.method,
                &outbound.url,
                &mut outbound.headers,
                length,
            )?;
        }
        outbound.payload = call.payload;
        self.client.send(&outbound).await
    }

    pub async fn call(&self, call: Call<'_>) -> Result<Answer> {
        let answer = Answer::read(self.send(call).await?).await?;
        match answer.status.is_success() {
            true => Ok(answer),
            false => Err(failed(&answer)),
        }
    }

    pub async fn create(&self, access: ContainerAccess) -> Result<()> {
        let mut call = Call::new(Method::PUT, "").query("restype", "container");
        let access = match access {
            ContainerAccess::Blob => Some("blob"),
            ContainerAccess::Container => Some("container"),
            ContainerAccess::Private => None,
        };
        if let Some(access) = access {
            call = call.header("x-ms-blob-public-access", access);
        }
        let answer = Answer::read(self.send(call).await?).await?;
        let error = failed(&answer);
        match answer.status.is_success() || error.name == "ContainerAlreadyExists" {
            true => Ok(()),
            false => Err(error),
        }
    }

    pub async fn exists(&self) -> Result<bool> {
        let call = Call::new(Method::HEAD, "").query("restype", "container");
        let answer = Answer::read(self.send(call).await?).await?;
        match answer.status {
            StatusCode::NOT_FOUND => Ok(false),
            status if status.is_success() => Ok(true),
            _ => Err(failed(&answer)),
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

    pub async fn get(
        &self,
        key: &str,
        range: Option<RangeInclusive<u64>>,
        etag: Option<&str>,
    ) -> Result<Option<Response>> {
        let mut call = Call::new(Method::GET, key);
        if let Some(range) = range {
            let range = format!("bytes={}-{}", range.start(), range.end());
            call = call.header("x-ms-range", range);
        }
        if let Some(etag) = etag {
            call = call.header("if-match", etag);
        }
        let response = self.send(call).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Ok(Some(response)),
            _ => Err(failed(&Answer::read(response).await?)),
        }
    }

    pub async fn upload(
        self: &Arc<Self>,
        key: &str,
        content: FileContent,
        mime_type: &str,
    ) -> Result<()> {
        let size = size_of(&content).await?;
        let headers = vec![("x-ms-blob-content-type", mime_type.to_owned())];
        if size < AT_ONCE {
            let mut call = Call::new(Method::PUT, key)
                .payload(part(&content, 0, size))
                .header("x-ms-blob-type", "BlockBlob");
            call.headers.extend(headers);
            return self.call(call).await.map(drop);
        }
        let blocks = in_pieces(size, piece_for(size), |piece| {
            let payload = part(&content, piece.start, piece.length);
            let (container, key) = (self.clone(), key.to_owned());
            async move { container.store_block(&key, piece, payload).await }
        });
        self.join_blocks(key, &blocks.await?, headers)
            .await
            .map(drop)
    }

    pub async fn store_block(&self, key: &str, piece: Piece, payload: Payload) -> Result<String> {
        let id = id_of(piece.number);
        let call = Call::new(Method::PUT, key)
            .query("comp", "block")
            .query("blockid", id.as_str())
            .payload(payload);
        self.call(call).await?;
        Ok(id)
    }

    pub async fn join_blocks(
        &self,
        key: &str,
        blocks: &[String],
        headers: Vec<(&str, String)>,
    ) -> Result<Answer> {
        let blocks: String = blocks
            .iter()
            .map(|id| format!("<Latest>{}</Latest>", escape(id)))
            .collect();
        let list = format!("<?xml version=\"1.0\"?><BlockList>{blocks}</BlockList>");
        let mut call = Call::new(Method::PUT, key)
            .query("comp", "blocklist")
            .header(CONTENT_TYPE.as_str(), "application/xml")
            .payload(list);
        call.headers.extend(headers);
        self.call(call).await
    }

    pub async fn blocks(&self, key: &str, kind: &str) -> Result<Option<Vec<(String, u64)>>> {
        let call = Call::new(Method::GET, key)
            .query("comp", "blocklist")
            .query("blocklisttype", kind);
        let answer = Answer::read(self.send(call).await?).await?;
        if answer.status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !answer.status.is_success() {
            return Err(failed(&answer));
        }
        let blocks = xml::all(answer.text(), "Block").into_iter();
        let blocks = blocks.filter_map(|block| {
            let size = xml::text(block, "Size")?.parse().ok()?;
            Some((xml::text(block, "Name")?, size))
        });
        Ok(Some(blocks.collect()))
    }

    pub async fn copy_from(&self, source: &Url, key: &str) -> Result<()> {
        let call = Call::new(Method::PUT, key)
            .header("if-none-match", "*")
            .header("x-ms-copy-source", source.as_str());
        self.call(call).await.map(drop)
    }

    pub async fn delete(&self, key: &str, etag: Option<&str>) -> Result<()> {
        let mut call = Call::new(Method::DELETE, key);
        if let Some(etag) = etag {
            call = call.header("if-match", etag);
        }
        let answer = Answer::read(self.send(call).await?).await?;
        match answer.status.is_success() || answer.status == StatusCode::NOT_FOUND {
            true => Ok(()),
            false => Err(failed(&answer)),
        }
    }

    pub fn upload_url(&self, key: &str, mime_type: &str) -> Result<Url> {
        let from = Timestamp::now();
        self.signed_url(key, "c", mime_type, (from, from + UPLOAD_LIFETIME))
    }

    pub fn signed_url(
        &self,
        key: &str,
        permission: &str,
        mime_type: &str,
        times: (Timestamp, Timestamp),
    ) -> Result<Url> {
        let account = Account::read(&self.connection)?;
        let Access::Key(shared) = &account.access else {
            return Err(Error::internal(
                "Uploads from the browser to Azure need a connection string with an account key.",
            ));
        };
        let place = format!("{}/{key}", self.name);
        let signature = shared.blob_signature(&place, permission, mime_type, times)?;
        let mut url = self.url(&account, key)?;
        url.set_query(Some(&signature));
        Ok(url)
    }
}

#[async_trait]
impl ObjectSource for Container {
    async fn describe(&self, _req: &Req, key: &str) -> Result<Option<StoredObject>> {
        let Some(found) = self.head(key).await? else {
            return Ok(None);
        };
        let size = length_in(&found).filter(|size| *size > 0);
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
        let response = self.get(key, range, None).await?;
        Ok(response.map(Response::into_body))
    }
}
