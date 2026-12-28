use std::{
    collections::HashMap,
    io,
    net::SocketAddr,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    task::{Context, Poll},
    time::Duration,
};

use bytes::Bytes;
use cargohold_contracts::{Body, Error, Response, Result, fetch_span, record_error};
use http::{
    HeaderMap, HeaderValue, Method, Request, StatusCode,
    header::{CONTENT_LENGTH, HOST, USER_AGENT},
};
use http_body_util::BodyExt;
use hyper::{
    body::{Frame, Incoming, SizeHint},
    client::conn::http1::{SendRequest, handshake},
};
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpStream, lookup_host},
    time::{sleep, timeout},
};
use tokio_rustls::TlsConnector;
use tracing::{Instrument, Span};
use url::{Host, Position, Url};

use crate::source::{Chunks, read_file};

pub const CONNECT: Duration = Duration::from_secs(10);
pub const ANSWER: Duration = Duration::from_secs(300);
const ATTEMPTS: u32 = 3;
const DELAY: Duration = Duration::from_millis(100);
const MAX_IDLE: usize = 100;

pub trait Connection: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Connection for T {}

pub async fn connect(url: &Url, addresses: &[SocketAddr]) -> Result<Box<dyn Connection>> {
    let connecting = async {
        let stream = TcpStream::connect(addresses).await?;
        stream.set_nodelay(true)?;
        if url.scheme() == "http" {
            return Ok(Box::new(stream) as Box<dyn Connection>);
        }
        let name = match url.host() {
            Some(Host::Domain(host)) => ServerName::try_from(host.to_owned())?,
            Some(Host::Ipv4(address)) => ServerName::IpAddress(address.into()),
            Some(Host::Ipv6(address)) => ServerName::IpAddress(address.into()),
            None => return Err(Error::internal("the address has no host")),
        };
        Ok(Box::new(TlsConnector::from(tls()?).connect(name, stream).await?) as _)
    };
    timeout(CONNECT, connecting).await?
}

fn tls() -> io::Result<Arc<ClientConfig>> {
    static CONFIG: LazyLock<Result<Arc<ClientConfig>, rustls::Error>> = LazyLock::new(|| {
        let provider = Arc::new(rustls_graviola::default_provider());
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Arc::new(config))
    });
    CONFIG.clone().map_err(io::Error::other)
}

pub fn host_of(url: &Url) -> &str {
    &url[Position::BeforeHost..Position::AfterPort]
}

pub fn into_body(body: Incoming) -> Body {
    let body = body.map_err(Error::from).into_data_stream();
    Body::Stream(Box::pin(body))
}

#[derive(Clone, Debug)]
pub enum Payload {
    Bytes(Bytes),
    File {
        path: PathBuf,
        start: u64,
        length: u64,
    },
}

impl Payload {
    pub fn length(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File { length, .. } => *length,
        }
    }

    async fn open(&self) -> Result<Outgoing> {
        let chunks = match self {
            Self::Bytes(bytes) => Chunks::Once((!bytes.is_empty()).then(|| bytes.clone())),
            Self::File {
                path,
                start,
                length,
            } => Chunks::Stream(read_file(path, *start, *length).await?),
        };
        Ok(Outgoing {
            chunks,
            length: self.length(),
        })
    }
}

impl<T: Into<Bytes>> From<T> for Payload {
    fn from(bytes: T) -> Self {
        Self::Bytes(bytes.into())
    }
}

struct Outgoing {
    chunks: Chunks,
    length: u64,
}

impl hyper::body::Body for Outgoing {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let chunk = self.chunks.poll_next(context);
        let fail = |error: Error| io::Error::other(error.message.clone());
        chunk.map(|chunk| Some(chunk.map_err(fail).transpose()?.map(Frame::data)))
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.length)
    }
}

#[derive(Clone, Debug)]
pub struct Outbound {
    pub method: Method,
    pub url: Url,
    pub headers: HeaderMap,
    pub payload: Payload,
}

impl Outbound {
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: HeaderMap::new(),
            payload: Bytes::new().into(),
        }
    }

    fn span(&self) -> Span {
        let host = self.url.host_str().unwrap_or_default();
        let port = self.url.port_or_known_default();
        fetch_span(&self.method, self.url.scheme(), host, port, self.url.path())
    }

    async fn request(&self) -> Result<Request<Outgoing>> {
        let target = &self.url[Position::BeforePath..Position::AfterQuery];
        let mut request = Request::new(self.payload.open().await?);
        *request.method_mut() = self.method.clone();
        *request.uri_mut() = target.try_into()?;
        *request.headers_mut() = self.headers.clone();
        let headers = request.headers_mut();
        headers.insert(HOST, HeaderValue::from_str(host_of(&self.url))?);
        headers
            .entry(USER_AGENT)
            .or_insert(HeaderValue::from_static("cargohold"));
        let has_body = ![Method::GET, Method::HEAD, Method::DELETE].contains(&self.method);
        if has_body || self.payload.length() > 0 {
            headers.insert(CONTENT_LENGTH, self.payload.length().into());
        }
        Ok(request)
    }
}

type Sender = SendRequest<Outgoing>;

#[derive(Debug, Default)]
pub struct Client {
    idle: Mutex<HashMap<String, Vec<Sender>>>,
}

fn record_answer(span: &Span, answer: &Result<Response>) {
    match answer {
        Ok(response) => {
            span.record("http.response.status_code", response.status().as_u16());
        }
        Err(error) => record_error(span, error),
    }
}

fn can_retry(status: StatusCode) -> bool {
    matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504)
}

impl Client {
    fn take(&self, origin: &str) -> Option<Sender> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        let senders = idle.get_mut(origin)?;
        senders.retain(|sender| !sender.is_closed());
        let index = senders.iter().position(Sender::is_ready)?;
        Some(senders.swap_remove(index))
    }

    fn keep(&self, origin: String, sender: Sender) {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        let senders = idle.entry(origin).or_default();
        if senders.len() < MAX_IDLE {
            senders.push(sender);
        }
    }

    async fn sender(&self, url: &Url) -> Result<Sender> {
        let host = url.host_str().unwrap_or_default();
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let port = url.port_or_known_default().unwrap_or(80);
        let addresses: Vec<_> = timeout(CONNECT, lookup_host((host, port)))
            .await??
            .collect();
        let stream = connect(url, &addresses).await?;
        let (sender, connection) = handshake(TokioIo::new(stream)).await?;
        tokio::spawn(connection);
        Ok(sender)
    }

    pub async fn send_once(&self, outbound: &Outbound) -> Result<Response> {
        let origin = outbound.url[..Position::BeforePath].to_owned();
        let mut request = outbound.request().await?;
        while let Some(mut sender) = self.take(&origin) {
            match timeout(ANSWER, sender.try_send_request(request)).await? {
                Ok(response) => {
                    self.keep(origin, sender);
                    return Ok(response.map(into_body));
                }
                Err(mut error) => match error.take_message() {
                    Some(unsent) => request = unsent,
                    None => return Err(error.into_error().into()),
                },
            }
        }
        let mut sender = self.sender(&outbound.url).await?;
        let response = timeout(ANSWER, sender.send_request(request)).await??;
        self.keep(origin, sender);
        Ok(response.map(into_body))
    }

    pub async fn send(&self, outbound: &Outbound) -> Result<Response> {
        let mut attempt = 1;
        loop {
            let span = outbound.span();
            let answer = self.send_once(outbound).instrument(span.clone()).await;
            record_answer(&span, &answer);
            let is_final = answer
                .as_ref()
                .is_ok_and(|response| !can_retry(response.status()));
            if is_final || attempt == ATTEMPTS {
                return answer;
            }
            sleep(DELAY * 2u32.pow(attempt - 1)).await;
            attempt += 1;
        }
    }
}
