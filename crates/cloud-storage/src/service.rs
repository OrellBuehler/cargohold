use std::{
    collections::BTreeMap,
    convert::Infallible,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    Body, Cms, Collection, Config, Create, LocalApi, Login, Start, Value, document, handle, json,
    start_with,
};
use http::{HeaderMap, Method, Request, Response, StatusCode, request::Parts};
use http_body_util::{BodyExt, Full};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use url::form_urlencoded;

pub type Reply = Response<Full<Bytes>>;

pub struct Asked {
    pub body: Bytes,
    pub headers: HeaderMap,
    pub method: Method,
    pub path: String,
    pub query: BTreeMap<String, String>,
}

impl Asked {
    fn new(parts: Parts, body: Bytes) -> Self {
        let query = parts.uri.query().unwrap_or_default().as_bytes();
        Self {
            body,
            headers: parts.headers,
            method: parts.method,
            path: parts.uri.path().into(),
            query: form_urlencoded::parse(query).into_owned().collect(),
        }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

pub fn reply(status: u16, headers: &[(&str, &str)], body: impl Into<Bytes>) -> Reply {
    let mut reply = Response::builder().status(status);
    for (name, value) in headers {
        reply = reply.header(*name, *value);
    }
    reply.body(Full::new(body.into())).unwrap()
}

#[derive(Clone, Default)]
pub struct Requests(Arc<Mutex<Vec<String>>>);

impl Requests {
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

pub async fn serve(answer: impl Fn(Asked) -> Reply + Send + Sync + 'static) -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let requests = Requests::default();
    let (answer, seen) = (Arc::new(answer), requests.clone());
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (answer, seen) = (answer.clone(), seen.clone());
            let service = service_fn(move |request: Request<Incoming>| {
                let (answer, seen) = (answer.clone(), seen.clone());
                async move {
                    let (parts, body) = request.into_parts();
                    let line = format!("{} {}", parts.method, parts.uri);
                    seen.0.lock().unwrap().push(line);
                    let Ok(body) = body.collect().await else {
                        let status = StatusCode::BAD_REQUEST.as_u16();
                        return Ok::<_, Infallible>(reply(status, &[], ""));
                    };
                    Ok(answer(Asked::new(parts, body.to_bytes())))
                }
            });
            tokio::spawn(http1::Builder::new().serve_connection(TokioIo::new(stream), service));
        }
    });
    (address, requests)
}

pub struct Site {
    pub cms: Cms,
    token: String,
}

impl Site {
    pub async fn start(config: Config) -> Self {
        let config = config.collection(Collection::new("users").auth(true));
        let cms = start_with(config, Start::Command).await.unwrap();
        let login = document! { "email": "dev@example.com", "password": "test" };
        let user = Create::new("users", login.clone()).override_access(true);
        cms.create(user).await.unwrap();
        let token = cms.login(Login::new("users", login)).await.unwrap().token;
        Self {
            cms,
            token: token.unwrap(),
        }
    }

    pub async fn ask(&self, slug: &str, filename: &str, prefix: &str) -> (StatusCode, Value) {
        let body = json!({
            "collectionSlug": slug, "docPrefix": prefix, "filename": filename, "filesize": 3,
            "mimeType": "image/png",
        });
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/upload-instructions")
            .header("authorization", format!("JWT {}", self.token))
            .header("content-type", "application/json")
            .body(Body::from(Bytes::from(body.to_string())))
            .unwrap();
        let (head, body) = handle(&self.cms, request).await.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        (head.status, serde_json::from_slice(&body).unwrap())
    }
}
