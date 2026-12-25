use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cargohold_contracts::*;
use cargohold_http::handle;
use http::{Request, StatusCode};

struct Failing;

#[async_trait]
impl ReadOperations for Failing {
    async fn find(&self, req: Req, _: Find) -> Result<Page> {
        let invalid = FieldError {
            label: None,
            locale: None,
            message: "Use a different title".into(),
            path: "title".into(),
            table_name: None,
        };
        let entity = Some(Entity::Collection("posts"));
        Err(Error::validation(&req.i18n, entity, None, vec![invalid]))
    }

    async fn find_by_id(&self, req: Req, _: FindById) -> Result<Option<Document>> {
        Err(Error::not_found(&req.i18n))
    }
}

async fn cms(posts: Collection, change: impl FnOnce(&mut Settings)) -> Cms {
    let mut settings = Settings::default();
    change(&mut settings);
    let config = Arc::new(SanitizedConfig {
        settings,
        collections: vec![Arc::new(posts.into())],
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
            read: Arc::new(Failing),
            ..Operations::default()
        },
    })
}

async fn get(cms: &Cms, path: &str) -> (StatusCode, Value) {
    let request = Request::get(path).body(Body::Empty).unwrap();
    let response = handle(cms, request).await;
    let status = response.status();
    let body = response.into_body().collect(usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

fn run(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.unwrap().block_on(test);
}

fn failing_endpoint(settings: &mut Settings) {
    let endpoint = Endpoint::get("/api-error-here", |_| async {
        Err::<Response, _>(Error::internal("the password is 123"))
    });
    settings.endpoints.push(endpoint);
}

#[test]
fn validation_details_stay_next_to_their_summary() {
    run(async {
        let cms = cms(Collection::new("posts"), |_| {}).await;
        let (status, body) = get(&cms, "/api/posts").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["errors"].as_array().unwrap().len(), 1);
        let error = &body["errors"][0];
        assert_eq!(error["name"], "ValidationError");
        assert_eq!(error["data"]["collection"], "posts");
        let details = &error["data"]["errors"][0];
        assert_eq!(details["message"], "Use a different title");
        assert_eq!(details["path"], "title");
    });
}

#[test]
fn a_root_hook_changes_body_and_status() {
    run(async {
        let seen = Arc::new(Mutex::new(None));
        let kept = seen.clone();
        let cms = cms(Collection::new("posts"), |settings| {
            failing_endpoint(settings);
            let hook = move |args: AfterErrorArgs| {
                *kept.lock().unwrap() = Some((args.error.message.clone(), args.result));
                let response = json!({ "errors": [null, 42, { "field": 42 }], "modified": true });
                Some(AfterErrorResult {
                    response: response.as_object().cloned(),
                    status: Some(StatusCode::BAD_REQUEST),
                    ..AfterErrorResult::default()
                })
            };
            settings.hooks.after_error.push(hook.into_function());
        })
        .await;
        let (status, body) = get(&cms, "/api/api-error-here").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let expected = json!({ "errors": [null, 42, { "field": 42 }], "modified": true });
        assert_eq!(body, expected);
        let (message, result) = seen.lock().unwrap().take().unwrap();
        assert_eq!(message, "the password is 123");
        let hidden = json!({ "errors": [{ "message": "Something went wrong." }] });
        assert_eq!(result, Some(hidden));
    });
}

#[test]
fn requests_to_graphql_are_marked() {
    run(async {
        let api = |req: Req| async move { json_response(StatusCode::OK, &json!(req.api)) };
        let cms = cms(Collection::new("posts"), |settings| {
            for path in ["/graphql", "/graphql-playground"] {
                settings.endpoints.push(Endpoint::get(path, api));
            }
        })
        .await;
        assert_eq!(get(&cms, "/api/graphql?draft=true").await.1, "GraphQL");
        assert_eq!(get(&cms, "/api/graphql-playground").await.1, "REST");
    });
}

#[test]
fn a_collection_hook_runs_before_the_root_hook() {
    run(async {
        let hook = |args: AfterErrorArgs| {
            let slug = args
                .collection
                .map(|collection| collection.slug.to_string());
            let response = json!({ "collection": slug, "before": args.result });
            Some(AfterErrorResult {
                response: response.as_object().cloned(),
                status: None,
                ..AfterErrorResult::default()
            })
        };
        let posts = Collection::new("posts").after_error(hook);
        let cms = cms(posts, |settings| {
            failing_endpoint(settings);
            let hook = |args: AfterErrorArgs| {
                let mut response = args.result?.as_object().cloned()?;
                response.insert("root".into(), true.into());
                Some(AfterErrorResult {
                    response: Some(response),
                    status: None,
                    ..AfterErrorResult::default()
                })
            };
            settings.hooks.after_error.push(hook.into_function());
        })
        .await;
        let (status, body) = get(&cms, "/api/posts/1").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let before = json!({ "errors": [{ "message": "Not Found" }] });
        let expected = json!({ "collection": "posts", "before": before, "root": true });
        assert_eq!(body, expected);

        let (status, body) = get(&cms, "/api/api-error-here").await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["root"], true);
        assert!(body.get("collection").is_none());
    });
}

#[test]
fn an_answer_keeps_every_cookie() {
    run(async {
        let cms = cms(Collection::new("posts"), |settings| {
            let endpoint = Endpoint::get("/set-two-cookies", |_| async {
                let mut response = json_response(StatusCode::OK, &json!({ "ok": true }))?;
                for cookie in ["first=1; Path=/", "second=2; Path=/"] {
                    response.headers_mut().append("set-cookie", cookie.parse()?);
                }
                Ok::<_, Error>(response)
            });
            settings.endpoints.push(endpoint);
        })
        .await;
        let request = Request::get("/api/set-two-cookies");
        let response = handle(&cms, request.body(Body::Empty).unwrap()).await;
        let cookies: Vec<_> = response.headers().get_all("set-cookie").iter().collect();
        assert_eq!(cookies, ["first=1; Path=/", "second=2; Path=/"]);
    });
}
