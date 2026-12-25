use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, LazyLock},
    time::Duration,
};

use cargohold_contracts::{
    Body, Error, ExternalHeadersArgs, File, Req, Response, Result, SkipSafeFetch, Upload,
};
use http::{
    HeaderMap, HeaderName, HeaderValue, Request, StatusCode,
    header::{
        ACCEPT, ACCEPT_ENCODING, CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, HOST, LOCATION,
        TE, TRANSFER_ENCODING, UPGRADE, USER_AGENT,
    },
};
use http_body_util::{BodyExt, Empty};
use hyper::{body::Incoming, client::conn::http1};
use hyper_util::rt::TokioIo;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpStream, lookup_host},
    time::timeout,
};
use tokio_rustls::TlsConnector;
use url::{Host, Url};

use crate::{
    address::{allow_list, is_allowed, is_public, origin, parse, resolve},
    data::ExternalFile,
};

const MAX_REDIRECTS: usize = 3;
const CONNECT: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(300);

pub struct Fetched {
    pub url: Url,
    pub response: http::Response<Incoming>,
}

impl Fetched {
    pub fn header(&self, name: HeaderName) -> Option<&str> {
        self.response.headers().get(name)?.to_str().ok()
    }

    pub fn into_body(self) -> Body {
        let body = self.response.into_body().map_err(Error::from);
        Body::Stream(Box::pin(body.into_data_stream()))
    }
}

pub async fn fetch(
    upload: &Upload,
    mut url: Url,
    skips_checks: bool,
    headers: impl Fn(&Url) -> HeaderMap,
) -> Result<Fetched> {
    let allowed = allow_list(upload);
    let skipped = upload.skip_safe_fetch.as_ref().filter(|_| skips_checks);
    for redirects in 0.. {
        let is_trusted = match skipped {
            Some(SkipSafeFetch::Always(skips)) => *skips,
            Some(SkipSafeFetch::For(skipped)) => is_allowed(&url, skipped),
            None => false,
        };
        let is_trusted = is_trusted || allowed.is_some_and(|allowed| is_allowed(&url, allowed));
        let response = send(&url, headers(&url), is_trusted).await;
        let response = response.map_err(|cause| match cause {
            Failure::Blocked(message) => Error::internal(message),
            Failure::Failed(message) if is_trusted => Error::internal(message),
            Failure::Failed(message) => {
                Error::internal(format!("Failed to fetch from {url}, {message}"))
            }
        })?;
        let fetched = Fetched {
            url: url.clone(),
            response,
        };
        if !fetched.response.status().is_redirection() {
            return Ok(fetched);
        }
        if redirects >= MAX_REDIRECTS {
            return Err(Error::api(
                format!("Too many redirects (max {MAX_REDIRECTS})"),
                StatusCode::FORBIDDEN,
            ));
        }
        let Some(location) = fetched.header(LOCATION) else {
            return Ok(fetched);
        };
        url = parse(location, Some(&url))?;
        if allowed.is_some_and(|allowed| !is_allowed(&url, allowed)) {
            return Err(Error::api(
                "Redirect target is not allowed.",
                StatusCode::BAD_REQUEST,
            ));
        }
    }
    unreachable!("the loop only ends with an answer")
}

pub async fn fetch_trusted(url: &str, headers: HeaderMap) -> Result<Response> {
    let upload = Upload::new().skip_safe_fetch(true);
    let fetched = fetch(&upload, parse(url, None)?, true, |_| headers.clone()).await?;
    let (parts, body) = fetched.response.into_parts();
    let body = body.map_err(Error::from).into_data_stream();
    Ok(Response::from_parts(parts, Body::Stream(Box::pin(body))))
}

pub async fn download(req: &Req, upload: &Upload, file: &ExternalFile) -> Result<File> {
    let found = resolve(req, &file.url)?;
    let headers = |url: &Url| {
        let is_same_origin = found.own_origin.as_ref() == Some(&origin(url));
        match &upload.external_file_header_filter {
            Some(filter) => filter.call(ExternalHeadersArgs {
                headers: HeaderMap::clone(&req.headers),
                is_same_origin,
                url: url.to_string(),
            }),
            None => {
                let cookie = req.headers.get(COOKIE).filter(|_| is_same_origin);
                HeaderMap::from_iter(cookie.map(|cookie| (COOKIE, cookie.clone())))
            }
        }
    };
    let fetched = fetch(upload, found.url, true, headers).await?;
    let status = fetched.response.status();
    if !status.is_success() {
        let message = format!("Failed to fetch file from {}", fetched.url);
        return Err(Error::api(message, status));
    }
    let mimetype = fetched.header(CONTENT_TYPE).unwrap_or_default().into();
    let data = fetched.response.into_body().collect().await?.to_bytes();
    Ok(File {
        name: file.filename.clone(),
        size: data.len() as u64,
        data,
        mimetype,
        ..File::default()
    })
}

enum Failure {
    Blocked(String),
    Failed(String),
}

impl<E: std::error::Error> From<E> for Failure {
    fn from(error: E) -> Self {
        Self::Failed(error.to_string())
    }
}

fn blocked(host: &str) -> String {
    format!(
        "Blocked unsafe attempt to {host}. This host resolves to a private or internal address. \
         If this is a trusted destination, allowlist it via the upload collection's \
         \"skipSafeFetch\" option \
         (https://payloadcms.com/docs/upload/overview#skip-safe-fetch)."
    )
}

async fn addresses(url: &Url, is_trusted: bool) -> Result<Vec<SocketAddr>, Failure> {
    let port = url.port_or_known_default().unwrap_or(80);
    let address = match url.host() {
        Some(Host::Domain(host)) => {
            let found: Vec<_> = lookup_host((host, port)).await?.collect();
            let is_safe = found.iter().all(|address| is_public(address.ip()));
            return if is_trusted || is_safe {
                Ok(found)
            } else {
                Err(Failure::Blocked(blocked(host)))
            };
        }
        Some(Host::Ipv4(address)) => IpAddr::V4(address),
        Some(Host::Ipv6(address)) => IpAddr::V6(address),
        None => return Err(Failure::Failed("the address has no host".into())),
    };
    if is_trusted || is_public(address) {
        Ok(vec![(address, port).into()])
    } else {
        Err(Failure::Failed(blocked(&address.to_string())))
    }
}

async fn send(
    url: &Url,
    mut headers: HeaderMap,
    is_trusted: bool,
) -> Result<http::Response<Incoming>, Failure> {
    for name in [
        CONNECTION,
        CONTENT_LENGTH,
        HOST,
        TE,
        TRANSFER_ENCODING,
        UPGRADE,
    ] {
        headers.remove(name);
    }
    headers.insert(
        HOST,
        HeaderValue::from_str(&url[url::Position::BeforeHost..url::Position::AfterPort])?,
    );
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    headers
        .entry(ACCEPT)
        .or_insert(HeaderValue::from_static("*/*"));
    headers
        .entry(USER_AGENT)
        .or_insert(HeaderValue::from_static("cargohold"));
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let mut request = Request::get(target).body(Empty::new())?;
    *request.headers_mut() = headers;

    let addresses = timeout(CONNECT, addresses(url, is_trusted)).await??;
    let stream = timeout(CONNECT, TcpStream::connect(&addresses[..])).await??;
    if url.scheme() == "http" {
        return exchange(stream, request).await;
    }
    let name = match url.host() {
        Some(Host::Domain(host)) => ServerName::try_from(host.to_owned())?,
        _ => ServerName::IpAddress(addresses[0].ip().into()),
    };
    let connect = TlsConnector::from(tls()?).connect(name, stream);
    exchange(timeout(CONNECT, connect).await??, request).await
}

async fn exchange(
    stream: impl AsyncRead + AsyncWrite + Send + Unpin + 'static,
    request: Request<Empty<&'static [u8]>>,
) -> Result<http::Response<Incoming>, Failure> {
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
    tokio::spawn(connection);
    Ok(timeout(ANSWER, sender.send_request(request)).await??)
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
