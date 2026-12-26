use std::sync::{Arc, Mutex};

use cargohold::{
    Body, Cms, Collection, Config, Document, Endpoint, Error, Memory, Response, handle, json,
    plugins::sentry::{CaptureExceptionArgs, SentryContextArgs, SentryOptions, sentry_plugin},
    start, text,
};
use http::{Request, StatusCode};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn cms(options: SentryOptions) -> Cms {
    let failing = Endpoint::get("/exception", |_| {
        Err::<Response, _>(Error::internal("Something broke"))
    });
    let posts = Collection::new("posts")
        .field(text("title"))
        .endpoints(vec![failing.clone()]);
    let config = Config::new("secret", Memory)
        .collection(posts)
        .endpoint(failing)
        .plugin(sentry_plugin(options));
    start(config).await.unwrap()
}

async fn get(cms: &Cms, path: &str) -> StatusCode {
    let request = Request::get(path).body(Body::Empty).unwrap();
    handle(cms, request).await.status()
}

#[test]
fn errors_are_captured_with_their_context() {
    run(async {
        let captured = Arc::new(Mutex::new(Vec::<(String, Document)>::new()));
        let own = captured.clone();
        let options = SentryOptions::new()
            .capture_errors([403])
            .capture_exception(move |args: CaptureExceptionArgs| {
                let message = args.error.message.clone();
                own.lock().unwrap().push((message, args.context));
                "id".into()
            })
            .context(|args: SentryContextArgs| {
                let mut context = args.default_context;
                context.insert("tags".into(), json!({ "app": "test" }));
                context
            });
        let cms = cms(options.clone()).await;
        let providers = &cms.config.admin.components["providers"];
        assert_eq!(
            providers[0],
            "@payloadcms/plugin-sentry/client#AdminErrorBoundary"
        );
        get(&cms, "/api/exception").await;
        get(&cms, "/api/posts/exception").await;
        assert_eq!(get(&cms, "/api/posts").await, StatusCode::FORBIDDEN);
        let captured = std::mem::take(&mut *captured.lock().unwrap());
        let contexts: Vec<_> = captured.iter().map(|(_, context)| json!(context)).collect();
        let tags = json!({ "app": "test" });
        assert_eq!(
            contexts,
            [
                json!({ "extra": {}, "tags": tags }),
                json!({ "extra": { "errorCollectionSlug": "posts" }, "tags": tags }),
                json!({ "extra": { "errorCollectionSlug": "posts" }, "tags": tags }),
            ]
        );
        assert_eq!(captured[0].0, "Something broke");

        for options in [options.enabled(false), SentryOptions::new()] {
            let cms = self::cms(options).await;
            assert!(cms.config.hooks.after_error.is_empty());
        }
    });
}

#[test]
fn errors_are_sent_to_the_address_in_the_dsn() {
    run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let dsn = format!("http://key@{address}/42");
        let cms = cms(SentryOptions::new().dsn(&*dsn)).await;
        get(&cms, "/api/exception").await;
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = vec![0; 8192];
        let length = stream.read(&mut request).await.unwrap();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        let request = String::from_utf8_lossy(&request[..length]).into_owned();
        assert!(request.starts_with("POST /api/42/envelope/ HTTP/1.1\r\n"));
        assert!(request.contains("sentry_version=7"));
        assert!(request.contains("sentry_key=key\r\n"));
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let lines: Vec<cargohold::Value> = body
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0]["dsn"], dsn);
        assert_eq!(lines[1]["type"], "event");
        assert_eq!(lines[2]["event_id"], lines[0]["event_id"]);
        let exception = json!({ "type": "APIError", "value": "Something broke" });
        assert_eq!(lines[2]["exception"]["values"], json!([exception]));
        assert_eq!(lines[2]["level"], "error");
    });
}
