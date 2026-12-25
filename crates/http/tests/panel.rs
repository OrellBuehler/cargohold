use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::*;
use cargohold_http::handle;
use http::{Request, StatusCode};

struct Fake;

fn found(data: &'static str, mimetype: &str) -> Option<File> {
    Some(File {
        data: data.into(),
        mimetype: mimetype.into(),
        ..File::default()
    })
}

#[async_trait]
impl Panel for Fake {
    fn file(&self, path: &str) -> Option<File> {
        match path {
            "index.html" => found("<script src=\"%ASSETS%/a.js\"></script>%BOOT%", "text/html"),
            "a.js" => found("plain", "text/javascript"),
            "a.js.gz" => found("compressed", "text/javascript"),
            _ => None,
        }
    }

    async fn layout(&self, req: Req) -> Result<Layout> {
        let locale = json!(req.locale).as_str().map(Into::into);
        Ok(Layout {
            locale,
            ..Layout::default()
        })
    }

    async fn page(&self, _: Req, args: PageArgs) -> Result<PageAnswer> {
        let PageArgs {
            segments,
            search_params,
        } = args;
        if segments == ["login"] {
            let url = "/admin".into();
            return Ok(PageAnswer::Redirect { url });
        }
        let view = Element::new("a#%ASSETS%</script>")
            .prop("segments", json!(segments))
            .prop("searchParams", search_params);
        let is_missing = segments == ["missing"];
        let view = PageView::new(json!(view), "list").not_found(is_missing);
        Ok(PageAnswer::View(Box::new(view)))
    }

    async fn call(&self, req: Req, call: ServerFunction) -> Result<Value> {
        Ok(json!({ "name": call, "locale": req.locale }))
    }
}

async fn cms(change: impl FnOnce(&mut Settings)) -> Cms {
    let mut settings = Settings::default();
    change(&mut settings);
    let config = Arc::new(SanitizedConfig {
        settings,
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
        operations: Operations {
            panel: Arc::new(Fake),
            ..Operations::default()
        },
    })
}

async fn send(cms: &Cms, request: Request<Body>) -> (StatusCode, http::HeaderMap, String) {
    let (head, body) = handle(cms, request).await.into_parts();
    let body = body.collect(usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    (head.status, head.headers, body)
}

async fn get(cms: &Cms, path: &str) -> (StatusCode, http::HeaderMap, String) {
    send(cms, Request::get(path).body(Body::Empty).unwrap()).await
}

fn run(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.unwrap().block_on(test);
}

#[test]
fn every_admin_address_answers_with_the_start_page() {
    run(async {
        let cms = cms(|_| {}).await;
        let path = "/admin/collections/a%20b?where[c]=d+e&tag=1&tag=2";
        let (status, headers, body) = get(&cms, path).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], "text/html; charset=utf-8");
        assert_eq!(headers["cache-control"], "no-store");
        assert_eq!(headers["accept-ch"], "Sec-CH-Prefers-Color-Scheme");
        let boot = body
            .strip_prefix("<script src=\"/admin/_panel/a.js\"></script>")
            .unwrap();
        assert!(boot.contains("a#%ASSETS%\\u003c/script>"), "{boot}");
        let boot: Value = serde_json::from_str(boot).unwrap();
        assert_eq!(boot["routes"], json!({ "admin": "/admin", "api": "/api" }));
        assert_eq!(
            boot["page"]["view"]["props"],
            json!({
                "segments": ["collections", "a b"],
                "searchParams": { "where[c]": "d e", "tag": ["1", "2"] },
            })
        );

        assert_eq!(get(&cms, "/admin").await.0, StatusCode::OK);
        assert_eq!(get(&cms, "/admin/missing").await.0, StatusCode::NOT_FOUND);
        let (status, headers, _) = get(&cms, "/admin/login").await;
        assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(headers["location"], "/admin");

        for path in ["/", "/administrator", "/admin/_panel/b.js"] {
            assert_eq!(get(&cms, path).await.0, StatusCode::NOT_FOUND, "{path}");
        }
        let request = Request::post("/admin").body(Body::Empty).unwrap();
        assert_eq!(send(&cms, request).await.0, StatusCode::NOT_FOUND);
    });
}

#[test]
fn files_are_cached_and_compressed() {
    run(async {
        let cms = cms(|_| {}).await;
        for (accepted, encoding, body) in [
            ("br, gzip", Some("gzip"), "compressed"),
            ("br, gzip;q=0", None, "plain"),
            ("", None, "plain"),
        ] {
            let request = Request::get("/admin/_panel/a.js")
                .header("accept-encoding", accepted)
                .body(Body::Empty)
                .unwrap();
            let (status, headers, text) = send(&cms, request).await;
            assert_eq!((status, text.as_str()), (StatusCode::OK, body));
            assert_eq!(headers["content-type"], "text/javascript");
            assert_eq!(
                headers["cache-control"],
                "public, max-age=31536000, immutable"
            );
            let sent = headers.get("content-encoding");
            assert_eq!(sent.and_then(|sent| sent.to_str().ok()), encoding);
        }
    });
}

#[test]
fn the_panel_can_be_mounted_elsewhere() {
    run(async {
        let moved = cms(|settings| {
            settings.base_path = "/cms".into();
            settings.trailing_slash = true;
        })
        .await;
        let (status, headers, _) = get(&moved, "/cms/admin?a=b").await;
        assert_eq!(status, StatusCode::PERMANENT_REDIRECT);
        assert_eq!(headers["location"], "/cms/admin/?a=b");
        let (_, _, body) = get(&moved, "/cms/admin/").await;
        assert!(body.starts_with("<script src=\"/cms/admin/_panel/a.js\">"));
        let (_, headers, _) = get(&moved, "/cms/admin/login/").await;
        assert_eq!(headers["location"], "/cms/admin");
        assert_eq!(
            get(&moved, "/cms/api/panel/layout/").await.0,
            StatusCode::OK
        );
        assert_eq!(get(&moved, "/admin/").await.0, StatusCode::NOT_FOUND);

        let root = cms(|settings| settings.routes.admin = "/".into()).await;
        assert_eq!(get(&root, "/").await.0, StatusCode::OK);
        assert_eq!(get(&root, "/_panel/a.js").await.2, "plain");
        let (_, headers, _) = get(&root, "//example.com/").await;
        assert_eq!(headers["location"], "/example.com");

        let disabled = cms(|settings| settings.admin.disable = true).await;
        assert_eq!(get(&disabled, "/admin").await.0, StatusCode::NOT_FOUND);
    });
}

#[test]
fn panel_data_is_served_below_the_api_route() {
    run(async {
        let cms = cms(|settings| {
            let localization = Localization::new(vec!["en".into(), "de".into()], "en");
            settings.localization = Some(localization);
        })
        .await;
        let layout = get(&cms, "/api/panel/layout?locale=de").await.2;
        let layout: Value = serde_json::from_str(&layout).unwrap();
        assert_eq!(layout["locale"], "de");

        let post = async |path: &str, body: Value| {
            let request = Request::post(path)
                .header("content-type", "application/json")
                .body(body.to_string().into());
            let (status, _, body) = send(&cms, request.unwrap()).await;
            (status, serde_json::from_str::<Value>(&body).unwrap())
        };
        let (_, page) = post("/api/panel/page", json!({ "segments": ["login"] })).await;
        assert_eq!(page, json!({ "type": "redirect", "url": "/admin" }));

        let path = "/api/panel/server-function";
        let args = json!({ "lang": "de" });
        let call = json!({ "name": "switch-language", "args": args, "locale": "de" });
        let (_, answer) = post(path, call).await;
        assert_eq!(answer["locale"], "de");
        assert_eq!(answer["name"]["name"], "switch-language");
        let (status, _) = post(path, json!({ "name": "unknown" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn open_graph_images_can_be_turned_off() {
    run(async {
        let request = |cms| async move {
            let path = "/api/og?title=Dashboard&description=Text&leader=a-b";
            let request = Request::get(path).body(Body::Empty).unwrap();
            let (head, body) = handle(&cms, request).await.into_parts();
            (head, body.collect(usize::MAX).await.unwrap())
        };
        let (head, body) = request(cms(|_| {}).await).await;
        assert_eq!(head.status, StatusCode::OK);
        assert_eq!(head.headers["content-type"], "image/png");
        assert!(body.starts_with(b"\x89PNG"));

        let off = cms(|settings| settings.admin.meta.default_og_image_type = "off".into()).await;
        let (head, body) = request(off).await;
        assert_eq!(head.status, StatusCode::BAD_REQUEST);
        let error = json!({ "error": "Open Graph images are disabled" });
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), error);
    });
}
