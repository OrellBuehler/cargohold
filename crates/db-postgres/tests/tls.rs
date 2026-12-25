use std::{path::Path, sync::Arc};

use cargohold::{Config, postgres, start};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::TlsAcceptor;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn path(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/certificates");
    folder.join(name).display().to_string()
}

async fn encrypting_server(certificate: &str) -> u16 {
    let certificate = CertificateDer::from_pem_file(path(certificate)).unwrap();
    let key = PrivateKeyDer::from_pem_file(path("server.key")).unwrap();
    let provider = Arc::new(rustls_graviola::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let url: tokio_postgres::Config = std::env::var("DATABASE_URL").unwrap().parse().unwrap();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let (acceptor, target) = (acceptor.clone(), url.get_ports()[0]);
            tokio::spawn(async move {
                let mut request = [0; 8];
                client.read_exact(&mut request).await.unwrap();
                assert_eq!(request, [0, 0, 0, 8, 4, 210, 22, 47]);
                client.write_all(b"S").await.unwrap();
                if let Ok(mut client) = acceptor.accept(client).await {
                    let mut server = TcpStream::connect(("127.0.0.1", target)).await.unwrap();
                    let _ = copy_bidirectional(&mut client, &mut server).await;
                }
            });
        }
    });
    port
}

fn url(host: &str, port: u16, options: &str) -> String {
    let url = std::env::var("DATABASE_URL").unwrap();
    let (login, address) = url.rsplit_once('@').unwrap();
    let (_, database) = address.split_once('/').unwrap();
    let database = database.split('?').next().unwrap();
    format!("{login}@{host}:{port}/{database}?{options}")
}

async fn error(url: String) -> Option<String> {
    let result = start(Config::new("secret", postgres(url))).await;
    result.err().map(|error| error.to_string())
}

#[test]
fn checks_the_certificate_of_the_server() {
    run(async {
        let port = encrypting_server("server.crt").await;
        let trusted = format!("sslrootcert={}", path("authority.crt"));

        assert_eq!(
            error(url("localhost", port, "sslmode=no-verify")).await,
            None
        );
        assert_eq!(error(url("localhost", port, &trusted)).await, None);
        for mode in ["prefer", "require", "verify-ca", "verify-full"] {
            let mode = format!("sslmode={mode}");
            let unknown = error(url("localhost", port, &mode)).await.unwrap();
            assert!(unknown.contains("UnknownIssuer"), "{unknown}");
            let options = format!("{mode}&{trusted}");
            assert_eq!(error(url("localhost", port, &options)).await, None);
            let other_name = error(url("127.0.0.1", port, &options)).await.unwrap();
            assert!(other_name.contains("not valid for name"), "{other_name}");
        }
    });
}

#[test]
fn follows_the_modes_of_libpq_when_asked() {
    run(async {
        let port = encrypting_server("server.crt").await;
        let trusted = format!("sslrootcert={}", path("authority.crt"));
        let error = async |options: &str| {
            error(url(
                "127.0.0.1",
                port,
                &format!("uselibpqcompat=true&{options}"),
            ))
            .await
        };

        assert_eq!(error("sslmode=prefer").await, None);
        assert_eq!(error("sslmode=require").await, None);
        assert_eq!(error(&format!("sslmode=require&{trusted}")).await, None);
        assert_eq!(error(&format!("sslmode=verify-ca&{trusted}")).await, None);
        assert!(error("sslmode=verify-ca").await.is_some());
        assert!(
            error(&format!("sslmode=verify-full&{trusted}"))
                .await
                .is_some()
        );
    });
}

#[test]
fn accepts_a_self_signed_certificate_that_is_named() {
    run(async {
        let port = encrypting_server("self-signed.crt").await;
        let options = format!("sslrootcert={}", path("self-signed.crt"));
        assert_eq!(error(url("localhost", port, &options)).await, None);
        assert!(error(url("127.0.0.1", port, &options)).await.is_some());
        let other = format!("sslrootcert={}", path("authority.crt"));
        assert!(error(url("localhost", port, &other)).await.is_some());
    });
}

#[test]
fn refuses_a_server_without_encryption() {
    run(async {
        let url = std::env::var("DATABASE_URL").unwrap();
        let separator = if url.contains('?') { '&' } else { '?' };
        let message = error(format!("{url}{separator}sslmode=no-verify"))
            .await
            .unwrap();
        assert!(message.contains("server does not support TLS"), "{message}");
    });
}

#[test]
fn ignores_unknown_options() {
    run(async {
        let url = std::env::var("DATABASE_URL").unwrap();
        let separator = if url.contains('?') { '&' } else { '?' };
        let url = format!("{url}{separator}pgbouncer=true&connection_limit=1");
        assert_eq!(error(url).await, None);
    });
}
