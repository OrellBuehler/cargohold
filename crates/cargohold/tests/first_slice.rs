use std::sync::Arc;

use bytes::Bytes;
use cargohold::{
    Access, AccessArgs, BeforeChangeArgs, Body, Cms, Collection, Config, Create, Delete, Document,
    DocumentExt, Error, Find, LocalApi, Result, Start, User, Value, db::PushSchema, document,
    field, handle, json, postgres, relationship, serve, start_with, text,
};
use http::{Request, StatusCode};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_postgres::NoTls;

fn posts() -> Collection {
    Collection::new("posts")
        .authorship(false)
        .versions(false)
        .create_access(|_| true)
        .read_access(published_or_logged_in)
        .field(text("title"))
        .field(text("status"))
        .field(relationship("related", ["posts", "users"]).has_many(true))
        .before_change(async |mut args: BeforeChangeArgs| {
            let title = args
                .data
                .text("title")
                .unwrap_or_default()
                .trim()
                .to_string();
            if title == "fail" {
                return Err(Error::internal("This title fails."));
            }
            args.data.insert("title".into(), title.into());
            Ok(args.data)
        })
}

fn published_or_logged_in(args: AccessArgs) -> Access {
    match args.user() {
        Some(_) => Access::Allow,
        None => field("status").equals("published").into(),
    }
}

async fn admin_client(url: &str) -> tokio_postgres::Client {
    let (client, connection) = tokio_postgres::connect(url, NoTls).await.unwrap();
    tokio::spawn(connection);
    client
}

fn with_database<F: Future<Output = ()>>(name: &str, test: impl FnOnce(String) -> F) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let client = admin_client(&url).await;
        let database = format!("cargohold_test_{name}");
        for statement in ["drop database if exists", "create database"] {
            client
                .batch_execute(&format!("{statement} {database}"))
                .await
                .unwrap();
        }
        let (server, _) = url.rsplit_once('/').unwrap();
        test(format!("{server}/{database}")).await;
        client
            .batch_execute(&format!("drop database {database} with (force)"))
            .await
            .unwrap();
    });
}

async fn cms(url: &str) -> Cms {
    let config = Config::new("secret", postgres(url)).collection(posts());
    let mode = Start::Development(PushSchema::default());
    start_with(config, mode).await.unwrap()
}

async fn request(cms: &Cms, method: &str, path: &str, body: &'static str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let response = handle(cms, request).await;
    let (head, body) = response.into_parts();
    assert_eq!(
        head.headers["access-control-allow-methods"],
        "PUT, PATCH, POST, GET, DELETE, OPTIONS"
    );
    let body: Bytes = body.collect(usize::MAX).await.unwrap();
    let body = std::str::from_utf8(&body).unwrap().parse().unwrap();
    (head.status, body)
}

#[test]
fn documents_are_created_and_found() {
    with_database("documents", async |url| {
        let cms = cms(&url).await;

        let (status, created) = request(
            &cms,
            "POST",
            "/api/posts",
            r#"{"title":"  Hello ","status":"published"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created["message"], "Post successfully created.");
        let doc = &created["doc"];
        assert_eq!(doc["id"], 1);
        assert_eq!(doc["title"], "Hello");
        let keys: Vec<_> = doc.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["id", "title", "status", "related", "updatedAt", "createdAt"]
        );

        let draft = cms
            .create(Create::new("posts", document! { "title": "Draft" }))
            .await
            .unwrap();
        assert_eq!(draft["status"], Value::Null);

        let (status, page) = request(&cms, "GET", "/api/posts", "").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            page,
            json!({
                "docs": [doc],
                "hasNextPage": false,
                "hasPrevPage": false,
                "limit": 10,
                "nextPage": null,
                "page": 1,
                "pagingCounter": 1,
                "prevPage": null,
                "totalDocs": 1,
                "totalPages": 1,
            })
        );

        let titles = async |find: Find| -> Result<Vec<Value>> {
            let docs = cms.find(find).await?.docs;
            Ok(docs.iter().map(|doc| doc["title"].clone()).collect())
        };
        let find = || Find::new("posts");
        assert_eq!(titles(find()).await.unwrap(), ["Hello"]);
        let user = User::new("users", document! { "id": 1 });
        assert_eq!(
            titles(find().user(user.clone())).await.unwrap(),
            ["Draft", "Hello"]
        );
        assert_eq!(
            titles(find().override_access(true).sort("title").limit(1).page(2))
                .await
                .unwrap(),
            ["Hello"]
        );
        assert_eq!(
            titles(
                find()
                    .user(user)
                    .filter(field("title").equals("Draft").or(field("id").is_in([7])))
            )
            .await
            .unwrap(),
            ["Draft"]
        );

        let error = cms.find(Find::new("pages")).await.unwrap_err();
        assert_eq!(
            error.message,
            "The collection with slug pages can't be found. Find Operation."
        );
        cms.db.disconnect().await.unwrap();
    });
}

#[test]
fn users_and_relationships_are_stored() {
    with_database("users", async |url| {
        let cms = cms(&url).await;
        let user = document! { "email": " Me@Example.com ", "password": "secret" };
        let create = |data: Document| cms.create(Create::new("users", data).override_access(true));
        let created = create(user.clone()).await.unwrap();
        assert_eq!(created["email"], "me@example.com");
        assert_eq!(created["collection"], "users");
        for hidden in ["password", "hash", "salt", "loginAttempts"] {
            assert!(!created.contains_key(hidden), "{hidden}");
        }

        let error = create(user).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: email");
        let short = document! { "email": "you@example.com", "password": "ab" };
        let error = create(short).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: password");

        let client = admin_client(&url).await;
        let row = client
            .query_one("select hash, length(salt) from users", &[])
            .await
            .unwrap();
        let hash: String = row.get(0);
        assert!(hash.starts_with("pbkdf2-sha256-v1:"));
        assert_eq!(hash.len(), 81);
        assert_eq!(row.get::<_, i32>(1), 64);

        let reader = User::new("users", created);
        let find = Find::new("users").user(reader);
        assert_eq!(cms.find(find.clone()).await.unwrap().docs.len(), 1);
        let error = cms
            .find(find.filter(field("hash").greater_than("a")))
            .await
            .unwrap_err();
        assert_eq!(error.message, "The following path cannot be queried: hash");

        let related = json!([
            { "relationTo": "users", "value": 1 },
            { "relationTo": "posts", "value": 1 },
        ]);
        let post = |data| cms.create(Create::new("posts", data).depth(0).override_access(true));
        let first = post(document! { "title": "first" }).await.unwrap();
        assert_eq!(first["related"], json!([]));
        let second = post(document! { "related": related.clone() })
            .await
            .unwrap();
        assert_eq!(second["related"], related);
        cms.db.disconnect().await.unwrap();
    });
}

#[test]
fn failures_change_nothing() {
    with_database("failures", async |url| {
        let cms = cms(&url).await;
        let count = async || {
            let found = cms.find(Find::new("posts").override_access(true)).await;
            found.unwrap().info.total_docs
        };

        let (status, body) = request(&cms, "POST", "/api/posts", r#"{"title":"fail"}"#).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            body,
            json!({ "errors": [{ "message": "Something went wrong." }] })
        );
        let (status, body) = request(&cms, "POST", "/api/posts", "{").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "errors": [{ "message": "Invalid JSON" }] }));
        let (status, body) = request(&cms, "GET", "/api/posts?where[nope][equals]=1", "").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["errors"][0]["data"], json!([{ "path": "nope" }]));
        let (status, body) = request(&cms, "GET", "/api/nope", "").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({ "message": "Route not found \"/api/nope\"" }));
        assert_eq!(count().await, 0);

        let quote = "x'); drop table posts; --";
        for title in ["a", quote] {
            cms.create(Create::new("posts", document! { "title": title }))
                .await
                .unwrap();
        }
        let everything = Delete::new("posts").filter(field("id").exists(true));
        let error = cms.delete(everything).await.unwrap_err();
        assert_eq!(error.status, StatusCode::FORBIDDEN);
        let error = cms
            .delete(Delete::new("posts").override_access(true))
            .await
            .unwrap_err();
        assert_eq!(
            error.message,
            "Missing 'where' query of documents to delete."
        );
        assert_eq!(count().await, 2);

        let req = cms.request(Default::default());
        let result: Result<Document> = req
            .transaction(async |req| {
                let args = Create::new("posts", document! { "title": "b" }).req(&req);
                req.cms.create(args).await?;
                Err(Error::internal("stop"))
            })
            .await;
        assert_eq!(result.unwrap_err().message, "stop");
        assert_eq!(count().await, 2);

        let deleted = cms
            .delete(
                Delete::new("posts")
                    .override_access(true)
                    .filter(field("title").equals(quote)),
            )
            .await
            .unwrap();
        assert_eq!(deleted.docs.len(), 1);
        assert_eq!(count().await, 1);
        cms.db.disconnect().await.unwrap();
    });
}

#[test]
fn tables_match_payload() {
    with_database("tables", async |url| {
        let cms = cms(&url).await;
        let client = admin_client(&url).await;
        let rows = client
            .query(
                "select concat_ws(' ', column_name, data_type, is_nullable, column_default)
                from information_schema.columns
                where table_name = 'posts' order by ordinal_position",
                &[],
            )
            .await
            .unwrap();
        let columns: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
        assert_eq!(
            columns,
            [
                "id integer NO nextval('posts_id_seq'::regclass)",
                "title character varying YES",
                "status character varying YES",
                "updated_at timestamp with time zone NO now()",
                "created_at timestamp with time zone NO now()",
            ]
        );
        let rows = client
            .query(
                "select indexname::text from pg_indexes where tablename = 'posts' order by 1",
                &[],
            )
            .await
            .unwrap();
        let indexes: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
        assert_eq!(
            indexes,
            ["posts_created_at_idx", "posts_pkey", "posts_updated_at_idx"]
        );
        cms.db.disconnect().await.unwrap();
    });
}

#[test]
fn requests_are_served_over_http() {
    with_database("http", async |url| {
        let cms = Arc::new(cms(&url).await);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let handler = {
            let cms = cms.clone();
            move |request| {
                let cms = cms.clone();
                async move { handle(&cms, request).await }
            }
        };
        let server = tokio::spawn(serve(listener, handler, async {
            let _ = stopped.await;
        }));

        let mut stream = TcpStream::connect(address).await.unwrap();
        let body = r#"{"title":"sent","status":"published"}"#;
        let head = "host: localhost\r\ncontent-type: application/json\r\nconnection: close";
        stream
            .write_all(
                format!(
                    "POST /api/posts HTTP/1.1\r\n{head}\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 201 Created\r\n"), "{answer}");
        assert!(
            answer.ends_with(r#""message":"Post successfully created."}"#),
            "{answer}"
        );

        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
        cms.db.disconnect().await.unwrap();
    });
}
