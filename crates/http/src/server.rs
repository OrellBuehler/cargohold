use std::{
    convert::Infallible,
    future::poll_fn,
    io,
    net::IpAddr,
    pin::{Pin, pin},
    task::{Context, Poll},
    time::Duration,
};

use bytes::Bytes;
use cargohold_contracts::{Body, Error, Response, Result};
use futures_core::Stream;
use http::{HeaderMap, HeaderValue, Request, StatusCode, Uri, header::HOST, uri::Scheme};
use http_body_util::BodyDataStream;
use hyper::{
    body::{Body as HyperBody, Frame, Incoming, SizeHint},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::{GracefulShutdown, Watcher},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
    runtime::Handle,
    time::{Instant, Sleep, sleep, sleep_until, timeout},
};
use tracing::{debug, warn};

use crate::tls::Tls;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REST_LIMIT: usize = 256 * 1024 * 1024;
const REST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub struct Server {
    header_timeout: Duration,
    request_timeout: Duration,
    shutdown_timeout: Duration,
    tls: Option<Tls>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            header_timeout: Duration::from_secs(60),
            request_timeout: Duration::from_secs(300),
            shutdown_timeout: Duration::from_secs(10),
            tls: None,
        }
    }
}

pub async fn serve<H, F>(
    listener: TcpListener,
    handler: H,
    shutdown: impl Future<Output = ()>,
) -> Result<()>
where
    H: Fn(Request<Body>) -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Response> + Send + 'static,
{
    Server::default().serve(listener, handler, shutdown).await
}

impl Server {
    pub fn header_timeout(mut self, timeout: Duration) -> Self {
        self.header_timeout = timeout;
        self
    }

    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    pub fn shutdown_timeout(mut self, timeout: Duration) -> Self {
        self.shutdown_timeout = timeout;
        self
    }

    pub fn tls(mut self, tls: Tls) -> Self {
        self.tls = Some(tls);
        self
    }

    pub async fn serve<H, F>(
        self,
        listener: TcpListener,
        handler: H,
        shutdown: impl Future<Output = ()>,
    ) -> Result<()>
    where
        H: Fn(Request<Body>) -> F + Clone + Send + Sync + 'static,
        F: Future<Output = Response> + Send + 'static,
    {
        let port = listener.local_addr()?.port();
        let connections = GracefulShutdown::new();
        let mut shutdown = pin!(shutdown);
        loop {
            let accepted = poll_fn(|cx| match shutdown.as_mut().poll(cx) {
                Poll::Ready(()) => Poll::Ready(None),
                Poll::Pending => listener.poll_accept(cx).map(Some),
            })
            .await;
            let (stream, visitor) = match accepted {
                None => break,
                Some(Ok((stream, address))) => (stream, (address.ip(), port)),
                Some(Err(error)) => {
                    warn!("could not accept a connection: {error}");
                    sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            let watcher = connections.watcher();
            let handler = handler.clone();
            let server = self.clone();
            tokio::spawn(async move {
                let Some(tls) = &server.tls else {
                    return server.connect(stream, visitor, handler, watcher).await;
                };
                match timeout(HANDSHAKE_TIMEOUT, tls.accept(stream)).await {
                    Ok(Ok(stream)) => server.connect(stream, visitor, handler, watcher).await,
                    Ok(Err(error)) => debug!("a TLS handshake failed: {error}"),
                    Err(_) => debug!("a TLS handshake took too long"),
                }
            });
        }
        drop(listener);
        if timeout(self.shutdown_timeout, connections.shutdown())
            .await
            .is_err()
        {
            warn!("stopped with requests still running");
        }
        Ok(())
    }

    async fn connect<H, F>(
        &self,
        stream: impl AsyncRead + AsyncWrite + Send + Unpin + 'static,
        visitor: (IpAddr, u16),
        handler: H,
        watcher: Watcher,
    ) where
        H: Fn(Request<Body>) -> F,
        F: Future<Output = Response> + Send + 'static,
    {
        let service = service_fn(|request: Request<Incoming>| {
            let deadline = Instant::now() + self.request_timeout;
            let mut request = request.map(|body| from_incoming(body, deadline));
            add_forwarded(request.headers_mut(), visitor, self.tls.is_some());
            if self.tls.is_some() {
                add_scheme(&mut request);
            }
            let response = tokio::spawn(handler(request));
            async move {
                let response = response.await.unwrap_or_else(|error| {
                    warn!("a request handler stopped: {error}");
                    let mut response = Response::default();
                    *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
                    response
                });
                Ok::<_, Infallible>(response.map(ResponseBody))
            }
        });
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(self.header_timeout)
            .serve_connection(TokioIo::new(stream), service);
        if let Err(error) = watcher.watch(connection).await {
            debug!("a connection ended early: {error}");
        }
    }
}

fn add_forwarded(headers: &mut HeaderMap, (address, port): (IpAddr, u16), is_https: bool) {
    let host = headers.get(HOST).cloned();
    let scheme = if is_https { "https" } else { "http" };
    let own = [
        ("x-forwarded-for", address.to_string().try_into().ok()),
        (
            "x-forwarded-host",
            host.or(Some(HeaderValue::from_static("localhost"))),
        ),
        ("x-forwarded-port", Some(port.into())),
        ("x-forwarded-proto", Some(HeaderValue::from_static(scheme))),
    ];
    for (name, value) in own {
        if let Some(value) = value {
            headers.entry(name).or_insert(value);
        }
    }
}

fn add_scheme(request: &mut Request<Body>) {
    let host = request.headers().get(HOST);
    let host = host.and_then(|host| host.to_str().ok());
    let uri = request.uri();
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let absolute = Uri::builder()
        .scheme(Scheme::HTTPS)
        .authority(host.unwrap_or("localhost"))
        .path_and_query(path)
        .build();
    if let Ok(uri) = absolute {
        *request.uri_mut() = uri;
    }
}

fn from_incoming(body: Incoming, deadline: Instant) -> Body {
    if body.is_end_stream() {
        Body::Empty
    } else {
        Body::Stream(Box::pin(RequestStream {
            body: Some(BodyDataStream::new(body)),
            deadline: Box::pin(sleep_until(deadline)),
        }))
    }
}

struct RequestStream {
    body: Option<BodyDataStream<Incoming>>,
    deadline: Pin<Box<Sleep>>,
}

impl Stream for RequestStream {
    type Item = Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let Some(body) = &mut self.body else {
            return Poll::Ready(None);
        };
        if let Poll::Ready(chunk) = Pin::new(body).poll_next(cx) {
            if chunk.is_none() {
                self.body = None;
            }
            return Poll::Ready(chunk.map(|chunk| chunk.map_err(Error::from)));
        }
        self.deadline.as_mut().poll(cx).map(|()| {
            let status = StatusCode::REQUEST_TIMEOUT;
            Some(Err(Error::api("The request took too long.", status)))
        })
    }
}

impl Drop for RequestStream {
    fn drop(&mut self) {
        let (Some(mut body), Ok(runtime)) = (self.body.take(), Handle::try_current()) else {
            return;
        };
        runtime.spawn(timeout(REST_TIMEOUT, async move {
            let mut left = REST_LIMIT;
            while let Some(Ok(chunk)) = poll_fn(|cx| Pin::new(&mut body).poll_next(cx)).await {
                left = left.saturating_sub(chunk.len());
                if left == 0 {
                    break;
                }
            }
        }));
    }
}

struct ResponseBody(Body);

impl HyperBody for ResponseBody {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, io::Error>>> {
        if let Body::Stream(stream) = &mut self.0 {
            return stream.as_mut().poll_next(cx).map(|chunk| {
                chunk.map(|chunk| {
                    chunk
                        .map(Frame::data)
                        .map_err(|error| io::Error::other(error.to_string()))
                })
            });
        }
        Poll::Ready(match std::mem::take(&mut self.0) {
            Body::Bytes(bytes) if !bytes.is_empty() => Some(Ok(Frame::data(bytes))),
            _ => None,
        })
    }

    fn is_end_stream(&self) -> bool {
        match &self.0 {
            Body::Empty => true,
            Body::Bytes(bytes) => bytes.is_empty(),
            Body::Stream(_) => false,
        }
    }

    fn size_hint(&self) -> SizeHint {
        match &self.0 {
            Body::Empty => SizeHint::with_exact(0),
            Body::Bytes(bytes) => SizeHint::with_exact(bytes.len() as u64),
            Body::Stream(_) => SizeHint::default(),
        }
    }
}
