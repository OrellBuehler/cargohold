use std::{
    io::{self, ErrorKind},
    sync::{Arc, LazyLock},
    time::Duration,
};

use bytes::Bytes;
use cargohold_contracts::{Error, Result, Value, fetch_span, json, record_error};
use http::{
    HeaderMap, HeaderValue, Method, Request, Uri,
    header::{
        ACCEPT, AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, LOCATION, USER_AGENT,
    },
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{client::conn::http1::handshake, ext::ReasonPhrase};
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::TlsConnector;
use tracing::Instrument;
use url::Url;

use crate::{Header, Js, SearchParams, WithParts, syntax::json_of};

const ANSWER_LIMIT: usize = 64 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: usize = 20;

static CONNECTOR: LazyLock<TlsConnector> = LazyLock::new(|| {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.into(),
    };
    let config = ClientConfig::builder_with_provider(Arc::new(rustls_graviola::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("the provider knows the default versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config).into()
});

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub struct Fetch {
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    body: Bytes,
    timeout: Duration,
}

impl Fetch {
    pub fn new(url: impl Js) -> Self {
        Self {
            url: url.to_text(),
            method: "GET".into(),
            headers: Vec::new(),
            body: Bytes::new(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn method(mut self, method: impl Js) -> Self {
        self.method = method.to_text().to_ascii_uppercase();
        self
    }

    pub fn set(mut self, name: impl Js, value: impl Js) -> Self {
        self.headers.push((name.to_text(), value.to_text()));
        self
    }

    pub fn body(mut self, body: impl Js) -> Self {
        self.body = body.to_text().into();
        self.with_type("text/plain;charset=UTF-8")
    }

    pub fn form(mut self, body: &SearchParams) -> Self {
        self.body = body.to_string().into();
        self.with_type("application/x-www-form-urlencoded;charset=UTF-8")
    }

    pub fn timeout(mut self, milliseconds: impl Js) -> Self {
        let milliseconds = milliseconds.to_number().max(0.0);
        self.timeout = Duration::from_millis(milliseconds as u64);
        self
    }

    fn with_type(mut self, content_type: &str) -> Self {
        let first = (CONTENT_TYPE.to_string(), content_type.into());
        self.headers.insert(0, first);
        self
    }
}

#[derive(Debug)]
pub struct Fetched {
    pub headers: HeaderMap,
    pub status: u16,
    pub status_text: String,
    pub url: String,
    body: Bytes,
}

impl Fetched {
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn bytes(&self) -> Bytes {
        self.body.clone()
    }

    pub fn json(&self) -> Result<Value> {
        json_of(&self.body)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub async fn fetch(request: Fetch) -> Result<Fetched> {
    match timeout(request.timeout, follow(request)).await {
        Ok(fetched) => fetched.map_err(|cause| failed(&cause)),
        Err(_) => Err(failed(&Error::internal(
            "the server did not answer in time",
        ))),
    }
}

fn failed(cause: &Error) -> Error {
    let message = &cause.message;
    let io = cause.source.as_ref().and_then(|own| own.downcast_ref());
    let code = match io.map(io::Error::kind) {
        Some(ErrorKind::ConnectionRefused) => "ECONNREFUSED",
        Some(ErrorKind::ConnectionReset) => "ECONNRESET",
        Some(ErrorKind::TimedOut) => "ETIMEDOUT",
        _ if message.contains("failed to lookup address") => "ENOTFOUND",
        _ => "UND_ERR",
    };
    Error::internal(format!("fetch failed: {message}"))
        .with_name("TypeError")
        .with_parts(json!({ "cause": { "code": code, "message": message } }))
}

async fn follow(request: Fetch) -> Result<Fetched> {
    let mut url = Url::parse(&request.url)?;
    let mut method = Method::try_from(request.method.as_str())?;
    let mut body = request.body;
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
    headers.insert(USER_AGENT, HeaderValue::from_static("cargohold"));
    for (name, value) in request.headers {
        headers.set_header(name, value)?;
    }
    for _ in 0..=MAX_REDIRECTS {
        let fetched = send(&url, &method, &headers, body.clone()).await?;
        let next = fetched.headers.get(LOCATION);
        let (true, Some(next)) = (matches!(fetched.status, 301..=303 | 307 | 308), next) else {
            return Ok(fetched);
        };
        let next = url.join(next.to_str()?)?;
        let becomes_get = match fetched.status {
            301 | 302 => method == Method::POST,
            303 => method != Method::HEAD,
            _ => false,
        };
        if becomes_get {
            method = Method::GET;
            body = Bytes::new();
            headers.remove(CONTENT_TYPE);
        }
        if next.origin() != url.origin() {
            headers.remove(AUTHORIZATION);
            headers.remove(COOKIE);
        }
        url = next;
    }
    Err(Error::internal("redirect count exceeded"))
}

async fn send(url: &Url, method: &Method, headers: &HeaderMap, body: Bytes) -> Result<Fetched> {
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default();
    let span = fetch_span(method, url.scheme(), host, port, url.path());
    let answer = exchange(url, method, headers, body);
    let answer = answer.instrument(span.clone()).await;
    match &answer {
        Ok(answer) => {
            span.record("http.response.status_code", answer.status);
        }
        Err(error) => record_error(&span, error),
    }
    answer
}

async fn exchange(url: &Url, method: &Method, headers: &HeaderMap, body: Bytes) -> Result<Fetched> {
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return Err(Error::internal(format!("{url} has no host")));
    };
    let is_encrypted = match url.scheme() {
        "http" => false,
        "https" => true,
        scheme => return Err(Error::internal(format!("unknown scheme {scheme}"))),
    };
    let address = match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().into(),
    };
    let own_host = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.into(),
    };
    let has_body = !body.is_empty() || ![Method::GET, Method::HEAD].contains(method);
    let length = body.len();
    let mut request = Request::new(Full::new(body));
    *request.method_mut() = method.clone();
    *request.uri_mut() = Uri::try_from(address)?;
    *request.headers_mut() = headers.clone();
    let own = request.headers_mut();
    own.insert(HOST, own_host.try_into()?);
    own.remove(CONTENT_LENGTH);
    if has_body {
        own.insert(CONTENT_LENGTH, length.into());
    }
    let stream = match timeout(CONNECT_TIMEOUT, connect(host, port, is_encrypted)).await {
        Ok(stream) => stream?,
        Err(_) => return Err(Error::internal(format!("could not connect to {host}"))),
    };
    let (mut sender, connection) = handshake(TokioIo::new(stream)).await?;
    let connection = tokio::spawn(connection);
    let answer = async {
        let (parts, body) = sender.send_request(request).await?.into_parts();
        let body = Limited::new(body, ANSWER_LIMIT).collect().await;
        let body = body.map_err(|error| Error::internal(error.to_string()))?;
        let own_reason = parts.extensions.get::<ReasonPhrase>();
        let reason = own_reason.map(|reason| String::from_utf8_lossy(reason.as_bytes()));
        let status_text = match reason {
            Some(reason) => reason.into_owned(),
            None => parts.status.canonical_reason().unwrap_or_default().into(),
        };
        Ok(Fetched {
            body: body.to_bytes(),
            headers: parts.headers,
            status: parts.status.as_u16(),
            status_text,
            url: url.to_string(),
        })
    };
    let answer = answer.await;
    connection.abort();
    answer
}

async fn connect(host: &str, port: u16, is_encrypted: bool) -> Result<Box<dyn Stream>> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let stream = TcpStream::connect((host, port)).await?;
    stream.set_nodelay(true)?;
    if !is_encrypted {
        return Ok(Box::new(stream));
    }
    let name = ServerName::try_from(host.to_string())?;
    Ok(Box::new(CONNECTOR.connect(name, stream).await?))
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        task::JoinHandle,
    };

    use super::*;

    async fn serve(answers: Vec<String>) -> (String, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = tokio::spawn(async move {
            let mut requests = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let length = stream.read(&mut request).await.unwrap();
                requests.push(String::from_utf8_lossy(&request[..length]).into_owned());
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
            requests
        });
        (address, requests)
    }

    #[tokio::test]
    async fn redirects_are_followed_like_in_node() {
        let (address, requests) = serve(vec![
            "HTTP/1.1 302 Found\r\nLocation: /next?a=1\r\nContent-Length: 0\r\n\r\n".into(),
            "HTTP/1.1 201 Created\r\nContent-Length: 8\r\n\r\n{\"a\": 1}".into(),
        ])
        .await;
        let request = Fetch::new(format!("{address}/first"))
            .method("post")
            .set("Content-Type", "application/json")
            .set("Authorization", "Bearer key")
            .body("{}");
        let fetched = fetch(request).await.unwrap();
        assert!(fetched.is_ok());
        assert_eq!(fetched.status, 201);
        assert_eq!(fetched.status_text, "Created");
        assert_eq!(fetched.url, format!("{address}/next?a=1"));
        assert_eq!(fetched.json().unwrap()["a"], 1);
        let requests = requests.await.unwrap();
        assert!(requests[0].starts_with("POST /first HTTP/1.1\r\n"));
        assert!(requests[0].contains("content-type: application/json\r\n"));
        assert!(requests[0].contains("content-length: 2\r\n"));
        assert!(requests[1].starts_with("GET /next?a=1 HTTP/1.1\r\n"));
        assert!(requests[1].contains("authorization: Bearer key\r\n"));
        assert!(!requests[1].contains("content-type"));
    }

    #[tokio::test]
    async fn failures_name_their_cause() {
        let error = fetch(Fetch::new("nothing")).await.unwrap_err();
        assert!(error.message.starts_with("fetch failed: "));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let error = fetch(Fetch::new(address).timeout(50)).await.unwrap_err();
        assert_eq!(
            error.message,
            "fetch failed: the server did not answer in time"
        );
    }
}
