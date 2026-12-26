use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::*;
use cargohold_http::handle;
use http::{Method, Request, StatusCode};

struct Echo;

fn echo(args: impl serde::Serialize) -> Document {
    match serde_json::to_value(args).unwrap() {
        Value::Object(args) => args,
        _ => Document::new(),
    }
}

fn page(args: impl serde::Serialize) -> Page {
    Page {
        docs: vec![echo(args)],
        info: PageInfo::unpaged(1, 10, 1),
    }
}

#[async_trait]
impl ReadOperations for Echo {
    async fn find(&self, req: Req, args: Find) -> Result<Page> {
        let mut page = page(args);
        page.docs[0].insert("reqLocale".into(), json!(req.locale));
        page.docs[0].insert("reqFallbackLocale".into(), json!(req.fallback_locale));
        page.docs[0].insert("reqLanguage".into(), json!(&*req.i18n.language));
        Ok(page)
    }

    async fn find_by_id(&self, _: Req, args: FindById) -> Result<Option<Document>> {
        Ok(Some(echo(args)))
    }
}

#[async_trait]
impl WriteOperations for Echo {
    async fn create(&self, req: Req, args: Create) -> Result<Document> {
        let mut doc = echo(args);
        let files = req.files.values().map(Vec::len).sum::<usize>();
        doc.insert("files".into(), files.into());
        doc.insert(
            "file".into(),
            req.file.as_ref().map(|file| file.name.as_str()).into(),
        );
        Ok(doc)
    }

    async fn duplicate(&self, _: Req, args: Duplicate) -> Result<Document> {
        Ok(echo(args))
    }

    async fn update(&self, _: Req, args: Update) -> Result<BulkResult> {
        Ok(BulkResult {
            docs: vec![echo(args)],
            errors: Vec::new(),
        })
    }

    async fn update_by_id(&self, _: Req, args: UpdateById) -> Result<Document> {
        Ok(echo(args))
    }

    async fn delete(&self, _: Req, _: Delete) -> Result<BulkResult> {
        let error = |id: i64, is_public| BulkError {
            id: id.into(),
            is_public,
            message: "secret".into(),
        };
        Ok(BulkResult {
            docs: Vec::new(),
            errors: vec![error(1, false), error(2, true)],
        })
    }

    async fn delete_by_id(&self, _: Req, args: DeleteById) -> Result<Document> {
        Ok(echo(args))
    }

    async fn validate(&self, _: Req, args: Validate) -> Result<ValidationResult> {
        Ok(ValidationResult {
            errors: Vec::new(),
            valid: args.locales == Some(["en", "de"].into()) && !args.override_access,
        })
    }

    async fn rename_file(&self, _: Req, args: RenameFile) -> Result<Document> {
        Ok(echo(args))
    }
}

#[async_trait]
impl GlobalOperations for Echo {
    async fn find_global(&self, _: Req, args: FindGlobal) -> Result<Option<Document>> {
        Ok(Some(echo(args)))
    }

    async fn update_global(&self, _: Req, args: UpdateGlobal) -> Result<Document> {
        Ok(echo(args))
    }
}

#[async_trait]
impl AuthOperations for Echo {
    async fn document_permissions(
        &self,
        _: Req,
        args: DocumentPermission,
    ) -> Result<CollectionPermissions> {
        Ok(CollectionPermissions {
            update: args.id.is_some().into(),
            ..CollectionPermissions::default()
        })
    }
}

async fn cms(change: impl FnOnce(&mut Settings)) -> Cms {
    let mut settings = Settings {
        localization: Some(Localization::new(vec!["en".into(), "de".into()], "en")),
        ..Settings::default()
    };
    for language in ["en", "de"] {
        let strings = Arc::new(Language::default());
        let languages = &mut settings.i18n.supported_languages;
        languages.insert(language.into(), strings);
    }
    change(&mut settings);
    let posts = Collection::new("posts")
        .labels(Labels::new("Post", "Posts"))
        .endpoint(Endpoint::get("/count", |_| {
            json_response(StatusCode::OK, &json!("mine"))
        }));
    let users = Collection::new("users").disable_duplicate(true);
    let config = Arc::new(SanitizedConfig {
        settings,
        collections: vec![Arc::new(posts.into()), Arc::new(users.into())],
        globals: vec![Arc::new(Global::new("menu").into())],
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
            read: Arc::new(Echo),
            write: Arc::new(Echo),
            globals: Arc::new(Echo),
            auth: Arc::new(Echo),
            ..Operations::default()
        },
    })
}

async fn send(cms: &Cms, request: Request<Body>) -> (StatusCode, Value) {
    let response = handle(cms, request).await;
    let status = response.status();
    let body = response.into_body().collect(usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn call(cms: &Cms, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => request
            .header("content-type", "application/json; charset=utf-8")
            .body(body.to_string().into()),
        None => request.body(Body::Empty),
    };
    send(cms, request.unwrap()).await
}

fn has(actual: &Value, expected: Value) {
    for (key, value) in expected.as_object().unwrap() {
        let actual_value = actual.get(key).unwrap_or(&Value::Bool(false));
        assert_eq!(actual_value, value, "{key} in {actual}");
    }
}

fn run(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.unwrap().block_on(test);
}

#[test]
fn permissions_without_a_real_id_are_those_of_a_new_document() {
    run(async {
        let cms = cms(|_| {}).await;
        for (id, expected) in [
            ("1e3", json!({ "update": true })),
            ("-1", json!({ "update": true })),
            ("0", json!({})),
            ("0.0", json!({})),
            ("abc", json!({})),
            ("", json!({})),
        ] {
            let path = format!("/api/posts/access/{id}");
            let (_, permissions) = call(&cms, Method::POST, &path, None).await;
            assert_eq!(permissions, expected, "{id}");
        }
    });
}

#[test]
fn collection_routes_pass_their_arguments() {
    run(async {
        let cms = cms(|_| {}).await;
        let (_, count) = call(&cms, Method::GET, "/api/posts/count", None).await;
        assert_eq!(count, "mine");

        let (status, doc) = call(
            &cms,
            Method::GET,
            "/api/posts/12?depth=0&trash=true&joins[tags]=false",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        has(
            &doc,
            json!({ "collection": "posts", "id": 12, "depth": 0, "trash": true, "joins": { "tags": false } }),
        );

        let (status, answer) = call(
            &cms,
            Method::POST,
            "/api/posts?draft=true&overrideAccess=true",
            Some(json!({ "title": "a" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        has(
            &answer["doc"],
            json!({ "data": { "title": "a" }, "draft": true, "overrideAccess": false }),
        );

        let (_, answer) = call(
            &cms,
            Method::PATCH,
            "/api/posts/1?autosave=true",
            Some(json!({ "a": 1 })),
        )
        .await;
        assert_eq!(answer["message"], "version:autosavedSuccessfully");
        has(&answer["doc"], json!({ "id": 1, "overrideLock": false }));

        let (_, answer) = call(
            &cms,
            Method::PATCH,
            "/api/posts?where[a][equals]=b&limit=3",
            Some(json!({ "a": 1 })),
        )
        .await;
        has(
            &answer["docs"][0],
            json!({ "where": { "a": { "equals": "b" } }, "limit": 3 }),
        );

        let (status, answer) = call(&cms, Method::DELETE, "/api/posts", None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            answer["errors"],
            json!([
                { "id": 1, "isPublic": false, "message": "Something went wrong." },
                { "id": 2, "isPublic": true, "message": "secret" },
            ])
        );

        let (_, answer) = call(&cms, Method::DELETE, "/api/posts/1?overrideLock=true", None).await;
        has(&answer["doc"], json!({ "id": 1, "overrideLock": true }));

        let (_, answer) = call(&cms, Method::POST, "/api/posts/1/duplicate", None).await;
        has(&answer["doc"], json!({ "id": 1, "draft": true }));
        let (status, _) = call(&cms, Method::POST, "/api/users/1/duplicate", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let path = "/api/posts/1/rename";
        let (_, answer) = call(&cms, Method::POST, path, Some(json!({ "filename": "b" }))).await;
        has(&answer["doc"], json!({ "filename": "b", "draft": false }));
        let (status, _) = call(&cms, Method::POST, path, Some(json!({ "filename": 1 }))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn validation_reads_locales() {
    run(async {
        let cms = cms(|_| {}).await;
        let path = "/api/posts/validate?locale=en&locale=de";
        let (_, answer) = call(&cms, Method::POST, path, Some(json!({}))).await;
        assert_eq!(answer, json!({ "errors": [], "valid": true }));
        let (status, answer) = call(&cms, Method::POST, path, Some(json!([]))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            answer["errors"][0]["message"],
            "Validation data must be an object."
        );
    });
}

#[test]
fn global_routes_pass_their_arguments() {
    run(async {
        let cms = cms(|_| {}).await;
        let (_, doc) = call(&cms, Method::GET, "/api/globals/menu?draft=true", None).await;
        has(&doc, json!({ "slug": "menu", "draft": true }));
        let (_, answer) = call(
            &cms,
            Method::POST,
            "/api/globals/menu/?draft=true",
            Some(json!({ "a": 1 })),
        )
        .await;
        assert_eq!(answer["message"], "version:draftSavedSuccessfully");
        has(&answer["result"], json!({ "data": { "a": 1 } }));
    });
}

#[test]
fn a_query_can_be_sent_as_a_body() {
    run(async {
        let cms = cms(|_| {}).await;
        let request = |content_type: &str, body: &str| {
            Request::post("/api/posts/7")
                .header("x-payload-http-method-override", "GET")
                .header("content-type", content_type)
                .body(body.to_string().into())
                .unwrap()
        };
        let form = request("application/x-www-form-urlencoded", "depth=2&draft=true");
        has(
            &send(&cms, form).await.1,
            json!({ "id": 7, "depth": 2, "draft": true }),
        );
        let body = r#"{"data":{"a":1},"depth":0,"flattenLocales":false}"#;
        has(
            &send(&cms, request("application/json", body)).await.1,
            json!({ "data": { "a": 1 }, "depth": 0, "flattenLocales": false }),
        );
    });
}

#[test]
fn locales_and_language_follow_the_request() {
    run(async {
        let localized = cms(|_| {}).await;
        let strict = cms(|settings| {
            let localization = settings.localization.take().unwrap();
            settings.localization = Some(localization.fallback(false));
        })
        .await;
        for (cms, query, language, expected) in [
            (&localized, "", "", json!(["en", "en", "en"])),
            (&localized, "locale=de", "de-CH", json!(["de", "en", "de"])),
            (
                &localized,
                "locale=xx&fallback-locale=none",
                "",
                json!(["en", false, "en"]),
            ),
            (
                &localized,
                "fallbackLocale=",
                "",
                json!(["en", false, "en"]),
            ),
            (
                &localized,
                "fallback-locale=",
                "",
                json!(["en", "en", "en"]),
            ),
            (
                &localized,
                "fallbackLocale=&fallback-locale=de",
                "",
                json!(["en", "de", "en"]),
            ),
            (
                &localized,
                "locale=*&fallbackLocale=de",
                "fr",
                json!(["all", "de", "en"]),
            ),
            (&strict, "locale=de", "", json!(["de", false, "en"])),
            (&strict, "locale=xx", "", json!(["xx", false, "en"])),
        ] {
            let request = Request::get(format!("/api/posts?{query}"))
                .header("accept-language", language)
                .body(Body::Empty)
                .unwrap();
            let (_, page) = send(cms, request).await;
            let doc = &page["docs"][0];
            assert_eq!(
                json!([
                    doc["reqLocale"],
                    doc["reqFallbackLocale"],
                    doc["reqLanguage"]
                ]),
                expected,
                "{query} {language}"
            );
        }
    });
}

#[test]
fn forms_carry_data_and_files() {
    run(async {
        let cms = cms(|settings| {
            settings
                .body_parser
                .insert("limits".into(), json!({ "fileSize": 9 }));
        })
        .await;
        let form = async |parts: &[(&str, &str)]| {
            let mut body = String::new();
            for (name, value) in parts {
                body += &format!(
                    "--b\r\nContent-Disposition: form-data; name={name}\r\n\r\n{value}\r\n"
                );
            }
            let request = Request::post("/api/posts")
                .header("content-type", "multipart/form-data; boundary=b")
                .body((body + "--b--").into());
            send(&cms, request.unwrap()).await
        };
        let data = ("_payload", r#"{"title":"a"}"#);
        let file = ("file; filename=a.txt", "text");

        let (status, answer) = form(&[data, file, ("other; filename=b.txt", "text")]).await;
        assert_eq!(status, StatusCode::CREATED);
        has(
            &answer["doc"],
            json!({ "data": { "title": "a" }, "file": "a.txt", "files": 2 }),
        );
        let (_, answer) = form(&[data, file, file]).await;
        has(&answer["doc"], json!({ "file": null, "files": 2 }));

        let (status, answer) = form(&[("file; filename=a", "too much text")]).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(
            answer["errors"][0],
            json!({ "name": "APIError", "data": { "size": 9 }, "message": "File size limit has been reached" })
        );
        for value in ["nonsense", r#"{"filename":"a"}"#] {
            let (status, _) = form(&[("file", value)]).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
    });
}
