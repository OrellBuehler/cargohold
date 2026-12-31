use std::{future::pending, sync::Arc, time::Duration};

use cargohold_contracts::{Body, Response, Result};
use cargohold_http::{Server, Tls};
use http::Request;
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName, pem::PemObject},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{Instant, sleep, timeout},
};
use tokio_rustls::TlsConnector;

const CERTIFICATE: &[u8] = include_bytes!("localhost.crt");
const KEY: &[u8] = include_bytes!("localhost.key");

fn run(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    let test = async { timeout(Duration::from_secs(20), test).await.unwrap() };
    runtime.unwrap().block_on(test);
}

async fn answer(request: Request<Body>) -> Response {
    let uri = request.uri().clone();
    match uri.path() {
        "/early" => Response::new("early".into()),
        "/slow" => {
            sleep(Duration::from_millis(300)).await;
            Response::new("slow".into())
        }
        "/panic" => panic!("on purpose"),
        "/forwarded" => {
            let headers = request.headers();
            let text = |name: &str| {
                let values = headers.get_all(format!("x-forwarded-{name}"));
                let values: Vec<_> = values.iter().map(|value| value.to_str().unwrap()).collect();
                values.join(", ")
            };
            let names = ["for", "host", "port", "proto"];
            Response::new(names.map(text).join(" | ").into())
        }
        _ => match request.into_body().collect(usize::MAX).await {
            Ok(body) => Response::new(format!("{uri} {}", body.len()).into()),
            Err(error) => {
                let mut response = Response::new(error.message.clone().into());
                *response.status_mut() = error.status;
                response
            }
        },
    }
}

async fn start(server: Server, stop: impl Future<Output = ()> + Send + 'static) -> TcpStream {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(server.serve(listener, answer, stop));
    TcpStream::connect(address).await.unwrap()
}

async fn read(stream: &mut (impl AsyncReadExt + Unpin)) -> String {
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n")
}

#[test]
fn https_is_served() {
    run(async {
        let tls = Tls::from_pem(CERTIFICATE, KEY).unwrap();
        let server = Server::default().tls(tls);
        let stream = start(server.clone(), pending()).await;
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from_pem_slice(CERTIFICATE).unwrap())
            .unwrap();
        let provider = Arc::new(rustls_graviola::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = ServerName::try_from("localhost").unwrap();
        let connector = TlsConnector::from(Arc::new(config));
        let mut stream = connector.connect(name.clone(), stream).await.unwrap();
        stream.write_all(get("/a?b=c").as_bytes()).await.unwrap();
        let answer = read(&mut stream).await;
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.ends_with("https://localhost/a?b=c 0"), "{answer}");
        let stream = start(server, pending()).await;
        let mut stream = connector.connect(name, stream).await.unwrap();
        stream
            .write_all(get("/forwarded").as_bytes())
            .await
            .unwrap();
        let answer = read(&mut stream).await;
        assert!(answer.ends_with(" | https"), "{answer}");
    });
}

#[test]
fn requests_without_a_proxy_name_their_visitor() {
    run(async {
        let ask = async |head: &str| {
            let mut stream = start(Server::default(), pending()).await;
            let port = stream.peer_addr().unwrap().port().to_string();
            let request = format!("GET /forwarded {head}\r\nconnection: close\r\n\r\n");
            stream.write_all(request.as_bytes()).await.unwrap();
            let answer = read(&mut stream).await;
            let (_, body) = answer.split_once("\r\n\r\n").unwrap();
            body.replace(&port, "PORT")
        };
        let plain = ask("HTTP/1.1\r\nhost: site.example:81").await;
        assert_eq!(plain, "127.0.0.1 | site.example:81 | PORT | http");
        assert_eq!(ask("HTTP/1.0").await, "127.0.0.1 | localhost | PORT | http");
        let proxied = "HTTP/1.1\r\nhost: a\r\nx-forwarded-for: 1.2.3.4\r\nX-Forwarded-For: 5.6.7.8\r\n\
            x-forwarded-host: b\r\nx-forwarded-port:\r\nx-forwarded-proto: https, http";
        assert_eq!(ask(proxied).await, "1.2.3.4, 5.6.7.8 | b |  | https, http");
    });
}

#[test]
fn a_wrong_key_is_refused() {
    let error = |result: Result<Tls>| result.unwrap_err().message.clone();
    assert!(error(Tls::from_pem(CERTIFICATE, CERTIFICATE)).contains("no items found"));
    assert!(error(Tls::from_files("missing.crt", "missing.key")).contains("missing.crt"));
}

#[test]
fn slow_clients_are_cut_off() {
    run(async {
        let limit = Duration::from_millis(200);
        let server = || {
            Server::default()
                .header_timeout(limit)
                .request_timeout(limit)
        };
        let mut stream = start(server(), pending()).await;
        stream.write_all(b"GET / HTTP/1.1\r\nhost:").await.unwrap();
        assert!(!read(&mut stream).await.contains("200"));

        let mut stream = start(server(), pending()).await;
        let head = b"POST / HTTP/1.1\r\nhost: a\r\ncontent-length: 9\r\n\r\nabc";
        stream.write_all(head).await.unwrap();
        let mut answer = [0; 32];
        stream.read_exact(&mut answer).await.unwrap();
        let answer = String::from_utf8_lossy(&answer);
        assert!(answer.contains("408 Request Timeout"), "{answer}");
    });
}

#[test]
fn an_early_answer_arrives_before_the_body_is_read() {
    run(async {
        let mut stream = start(Server::default(), pending()).await;
        let size = 30_000_000;
        let head = format!("POST /early HTTP/1.1\r\nhost: a\r\ncontent-length: {size}\r\n\r\n");
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&vec![0; size]).await.unwrap();
        stream.write_all(get("/next").as_bytes()).await.unwrap();
        let answer = read(&mut stream).await;
        assert!(answer.contains("\r\n\r\nearly"), "{answer}");
        assert!(answer.ends_with("/next 0"), "{answer}");
    });
}

#[test]
fn a_panic_ends_only_its_request() {
    run(async {
        let mut stream = start(Server::default(), pending()).await;
        let head = b"GET /panic HTTP/1.1\r\nhost: a\r\n\r\n";
        stream.write_all(head).await.unwrap();
        stream.write_all(get("/next").as_bytes()).await.unwrap();
        let answer = read(&mut stream).await;
        assert!(answer.starts_with("HTTP/1.1 500"), "{answer}");
        assert!(answer.ends_with("/next 0"), "{answer}");
    });
}

#[test]
fn running_requests_finish_before_the_server_stops() {
    run(async {
        let (stop, stopped) = oneshot::channel::<()>();
        let stopped = async {
            let _ = stopped.await;
        };
        let mut stream = start(Server::default(), stopped).await;
        let address = stream.peer_addr().unwrap();
        let head = b"GET /slow HTTP/1.1\r\nhost: a\r\n\r\n";
        stream.write_all(head).await.unwrap();
        sleep(Duration::from_millis(100)).await;
        let started = Instant::now();
        stop.send(()).unwrap();
        assert!(read(&mut stream).await.ends_with("slow"));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(TcpStream::connect(address).await.is_err());
    });
}
