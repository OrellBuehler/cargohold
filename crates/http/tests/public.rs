use std::{env, fs, sync::Arc};

use cargohold_contracts::*;
use cargohold_http::handle;
use http::{Request, StatusCode};

async fn cms() -> Cms {
    let config = Arc::new(SanitizedConfig {
        settings: Settings::default(),
        collections: Vec::new(),
        globals: Vec::new(),
        blocks: Vec::new(),
    });
    let db = DatabaseAdapter::connect(&Memory, config.clone())
        .await
        .unwrap();
    Cms::new(CmsParts {
        config,
        kv: KvAdapter::connect(&Memory, db.clone()).await.unwrap(),
        db,
        email: None,
        operations: Operations::default(),
    })
}

#[test]
fn files_of_the_public_folder_are_sent() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let folder = env::temp_dir().join(format!("cargohold-public-{}", std::process::id()));
        fs::create_dir_all(folder.join("public/icons")).unwrap();
        fs::write(folder.join("secret.txt"), "secret").unwrap();
        fs::write(folder.join("public/logo.svg"), "<svg></svg>").unwrap();
        fs::write(folder.join("public/icons/empty"), "").unwrap();
        env::set_current_dir(&folder).unwrap();
        let cms = cms().await;
        let send = async |method: &str, path: &str, headers: &[(&str, &str)]| {
            let mut request = Request::builder().method(method).uri(path);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let response = handle(&cms, request.body(Body::Empty).unwrap()).await;
            let (parts, body) = response.into_parts();
            let body = body.collect(1000).await.unwrap();
            let text = String::from_utf8(body.to_vec()).unwrap();
            (parts.status, parts.headers, text)
        };

        let (status, headers, text) = send("GET", "/logo.svg?v=1", &[]).await;
        assert_eq!((status, text.as_str()), (StatusCode::OK, "<svg></svg>"));
        assert_eq!(headers["content-type"], "image/svg+xml");
        assert_eq!(headers["content-length"], "11");
        assert_eq!(headers["cache-control"], "public, max-age=0");
        let tag = headers["etag"].to_str().unwrap();
        let (status, _, text) = send("GET", "/logo.svg", &[("if-none-match", tag)]).await;
        assert_eq!((status, text.as_str()), (StatusCode::NOT_MODIFIED, ""));
        let (status, headers, text) = send("GET", "/logo.svg", &[("range", "bytes=1-3")]).await;
        assert_eq!(
            (status, text.as_str()),
            (StatusCode::PARTIAL_CONTENT, "svg")
        );
        assert_eq!(headers["content-range"], "bytes 1-3/11");
        let (status, headers, _) = send("GET", "/logo.svg", &[("range", "bytes=20-")]).await;
        assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(headers["content-range"], "bytes */11");
        let (status, headers, text) = send("GET", "/icons/empty", &[]).await;
        assert_eq!((status, text.as_str()), (StatusCode::OK, ""));
        assert_eq!(headers["content-type"], "application/octet-stream");
        for (method, path) in [
            ("GET", "/icons"),
            ("GET", "/missing.svg"),
            ("GET", "/%2e%2e/secret.txt"),
            ("POST", "/logo.svg"),
        ] {
            let (status, _, text) = send(method, path, &[]).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
            assert!(text.contains("Route not found"), "{text}");
        }
        fs::remove_dir_all(folder).unwrap();
    });
}
