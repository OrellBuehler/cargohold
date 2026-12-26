use std::sync::{Arc, Mutex};

use cargohold::{
    AfterErrorArgs, AfterErrorResult, Body, Cms, Collection, Config, Create, Document, Error,
    Global, GraphqlConfig, GraphqlOperation, LocalApi, Localization, Memory, UpdateById,
    ValidateArgs, Validity, Value, document, group, handle, join, json, relationship, start, text,
};
use http::{HeaderMap, Method, Request, StatusCode, header};

const PASSWORD: &str = "a long password";

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
    body: Value,
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn cms(change: impl FnOnce(Config) -> Config) -> Cms {
    start(change(Config::new("secret", Memory))).await.unwrap()
}

async fn send(cms: &Cms, headers: &[(&str, &str)], body: impl Into<Body>) -> Answer {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri("/api/graphql")
        .header(header::HOST, "localhost");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = handle(cms, request.body(body.into()).unwrap()).await;
    let (parts, body) = response.into_parts();
    let body = body.collect(usize::MAX).await.unwrap();
    Answer {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8(body.to_vec()).unwrap(),
        body: serde_json::from_slice(&body).unwrap_or_default(),
    }
}

async fn ask(cms: &Cms, token: Option<&str>, query: &str) -> Answer {
    let authorization = format!("JWT {}", token.unwrap_or_default());
    let headers = [
        ("content-type", "application/json"),
        ("authorization", &authorization),
    ];
    send(cms, &headers, json!({ "query": query }).to_string()).await
}

fn message(answer: &Answer) -> &str {
    answer.body["errors"][0]["message"].as_str().unwrap()
}

fn open(slug: &str) -> Collection {
    Collection::new(slug)
        .versions(false)
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
}

#[test]
fn users_log_in_and_out() {
    run(async {
        let users = open("users").auth(true).field(text("name"));
        let cms = cms(|config| config.collection(users)).await;
        let data = document! { "email": "dev@example.com", "password": PASSWORD, "name": "Dev" };
        cms.create(Create::new("users", data)).await.unwrap();

        let login = format!(
            r#"mutation {{ loginUser(email: "dev@example.com", password: "{PASSWORD}") {{ token exp user {{ email name }} }} }}"#
        );
        let answer = ask(&cms, None, &login).await;
        let data = &answer.body["data"]["loginUser"];
        assert_eq!(
            data["user"],
            json!({ "email": "dev@example.com", "name": "Dev" })
        );
        assert!(data["exp"].is_number());
        let token = data["token"].as_str().unwrap();
        let cookie = |answer: &Answer| {
            let cookie = answer.headers.get(header::SET_COOKIE).unwrap();
            cookie.to_str().unwrap().to_owned()
        };
        assert!(cookie(&answer).starts_with(&format!("payload-token={token};")));

        let me = "{ meUser { collection token user { name _strategy } } }";
        let answer = ask(&cms, Some(token), me).await;
        assert_eq!(
            answer.body["data"]["meUser"],
            json!({
                "collection": "users",
                "token": token,
                "user": { "name": "Dev", "_strategy": "local-jwt" },
            })
        );
        let answer = ask(&cms, None, me).await;
        assert_eq!(answer.body["data"]["meUser"]["user"], Value::Null);

        let answer = ask(&cms, Some(token), "mutation { logoutUser }").await;
        assert!(answer.body["errors"].is_null(), "{}", answer.body);
        assert!(cookie(&answer).starts_with("payload-token=;"));
        let answer = ask(&cms, Some(token), me).await;
        assert_eq!(answer.body["data"]["meUser"]["user"], Value::Null);

        let wrong = login.replace(PASSWORD, "wrong");
        let answer = ask(&cms, None, &wrong).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.body["errors"][0]["extensions"]["statusCode"],
            json!(401)
        );
    });
}

#[test]
fn requests_are_refused_like_by_graphql_http() {
    run(async {
        let cms = cms(|config| config.collection(open("posts").field(text("title")))).await;
        let json_type = ("content-type", "application/json");
        let body = r#"{"query":"{ __typename }"}"#;

        let answer = send(&cms, &[json_type], body).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body, json!({ "data": { "__typename": "Query" } }));
        assert_eq!(
            answer.headers[header::CONTENT_TYPE],
            "application/json; charset=utf-8"
        );
        let new_type = ("accept", "application/graphql-response+json");
        let answer = send(&cms, &[json_type, new_type], body).await;
        assert_eq!(
            answer.headers[header::CONTENT_TYPE],
            "application/graphql-response+json; charset=utf-8"
        );
        let answer = send(&cms, &[json_type, new_type], r#"{"query":"{"}"#).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        let answer = send(&cms, &[json_type, ("accept", "text/html")], body).await;
        assert_eq!(answer.status, StatusCode::NOT_ACCEPTABLE);
        let answer = send(&cms, &[("content-type", "text/plain")], body).await;
        assert_eq!(answer.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
        for (body, expected) in [
            ("[]", "JSON body must be an object"),
            ("{}", "Missing query"),
            (r#"{"query":1}"#, "Invalid query"),
            (r#"{"query":"","variables":[]}"#, "Invalid variables"),
            (r#"{"query":"","operationName":1}"#, "Invalid operationName"),
        ] {
            let answer = send(&cms, &[json_type], body).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(message(&answer), expected, "{body}");
        }
    });
}

fn fails(name: &str, error: fn() -> Error) -> GraphqlOperation {
    GraphqlOperation::new(name, "String").resolve(move |_| Err::<Value, _>(error()))
}

fn failing() -> GraphqlConfig {
    GraphqlConfig::new().queries([
        fails("hidden", || Error::internal("the password is 123")),
        fails("shown", || Error::api("Not now", StatusCode::CONFLICT)),
    ])
}

#[test]
fn errors_have_the_shape_of_payload() {
    run(async {
        let answer = ask(
            &cms(|config| config.graphql(failing())).await,
            None,
            "{ hidden shown }",
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK);
        let error = |name: &str, status: u16, message: &str, column: u8, path: &str| {
            json!({
                "extensions": { "name": name, "statusCode": status },
                "locations": [{ "line": 1, "column": column }],
                "message": message,
                "path": [path],
            })
        };
        let mut errors = answer.body["errors"].clone();
        errors[0]["extensions"]
            .as_object_mut()
            .unwrap()
            .remove("data");
        errors[1]["extensions"]
            .as_object_mut()
            .unwrap()
            .remove("data");
        let hidden = error("APIError", 500, "Something went wrong.", 3, "hidden");
        let shown = error("APIError", 409, "Not now", 10, "shown");
        assert_eq!(errors, json!([hidden, shown]));
        assert_eq!(
            answer.body["data"],
            json!({ "hidden": null, "shown": null })
        );

        let hook = |args: AfterErrorArgs| {
            let mut result = args.graphql_result?;
            result["message"] = "changed".into();
            Some(AfterErrorResult {
                graphql_result: Some(result),
                ..AfterErrorResult::default()
            })
        };
        let cms = cms(|config| config.graphql(failing()).debug(true).after_error(hook)).await;
        let answer = ask(&cms, None, "{ hidden }").await;
        assert_eq!(message(&answer), "changed");
        let stack = answer.body["errors"][0]["extensions"]["stack"].as_str();
        assert!(stack.unwrap().contains("the password is 123"));
    });
}

#[test]
fn every_operation_has_its_own_request() {
    run(async {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let marker = || {
            let seen = seen.clone();
            text("marker").validate(move |args: ValidateArgs| {
                let locale = args.req.locale.clone();
                seen.lock()
                    .unwrap()
                    .push((locale, args.req.transaction.is_some()));
                Validity::Valid
            })
        };
        let posts = open("posts")
            .field(text("title").localized())
            .field(marker());
        let menu = Global::new("menu")
            .update_access(|_| true)
            .versions(false)
            .field(marker());
        let cms = cms(|config| {
            config
                .collection(posts)
                .global(menu)
                .localization(Localization::new(["en".into(), "de".into()], "en"))
        })
        .await;
        let query = r#"mutation {
            a: createPost(data: { title: "Titel" }, locale: de) { title }
            b: createPost(data: { title: "Title" }) { title }
        }"#;
        let answer = ask(&cms, None, query).await;
        let expected = json!({ "a": { "title": "Titel" }, "b": { "title": "Title" } });
        assert_eq!(answer.body["data"], expected);
        let titles = "{ Posts(sort: \"id\") { docs { title } } }";
        let answer = ask(&cms, None, titles).await;
        let docs = json!([{ "title": null }, { "title": "Title" }]);
        assert_eq!(answer.body["data"]["Posts"]["docs"], docs);

        seen.lock().unwrap().clear();
        let query = r#"mutation {
            a: validatePost(data: { marker: "a" }) { valid }
            b: validateMenu(data: { marker: "b" }) { valid }
        }"#;
        let answer = ask(&cms, None, query).await;
        let expected = json!({ "a": { "valid": true }, "b": { "valid": true } });
        assert_eq!(answer.body["data"], expected, "{}", answer.body);
        let seen = seen.lock().unwrap();
        assert!(!seen.is_empty());
        assert!(seen.iter().all(|(_, has_transaction)| !has_transaction));
    });
}

fn nested(levels: usize) -> String {
    let (open, close) = ("self { ".repeat(levels), "} ".repeat(levels));
    format!("{{ Posts {{ docs {{ {open} id {close} }} }} }}")
}

fn chained(levels: usize) -> String {
    let fragment = |index| {
        let next = index + 1;
        format!("fragment F{index} on Post {{ self {{ ...F{next} }} }} ")
    };
    let fragments: String = (0..levels).map(fragment).collect();
    format!("{{ Posts {{ docs {{ ...F0 }} }} }} {fragments} fragment F{levels} on Post {{ id }}")
}

#[test]
fn deep_queries_do_not_overflow_the_stack() {
    run(async {
        let posts = open("posts").field(relationship("self", "posts"));
        let graphql = GraphqlConfig::new().max_complexity(i64::MAX);
        let cms = cms(|config| config.collection(posts).graphql(graphql)).await;
        let post = cms.create(Create::new("posts", Document::new()));
        let id = post.await.unwrap()["id"].clone();
        let data = document! { "self": id.clone() };
        cms.update_by_id(UpdateById::new("posts", id.as_i64().unwrap(), data))
            .await
            .unwrap();

        for (query, levels) in [(nested(197), 197), (chained(98), 98)] {
            let answer = ask(&cms, None, &query).await;
            let inner = format!("{{\"id\":{id}}}");
            let expected = format!(
                "{{\"data\":{{\"Posts\":{{\"docs\":[{}{inner}{}]}}}}}}",
                "{\"self\":".repeat(levels),
                "}".repeat(levels)
            );
            assert_eq!(answer.text, expected);
        }
        for query in [
            nested(100_000),
            chained(1_000),
            "{a".repeat(100_000),
            format!("{{ a(b: {}", "[".repeat(100_000)),
            format!("query A($a: {}", "[".repeat(100_000)),
        ] {
            let answer = ask(&cms, None, &query).await;
            assert!(answer.body["data"].is_null());
            let message = message(&answer);
            assert!(message.contains("nested"), "{message}");
        }
    });
}

#[test]
fn groups_and_related_documents_are_selected() {
    run(async {
        let people = open("people").field(text("name")).field(text("notes"));
        let posts = open("posts").field(
            group("meta")
                .field(text("note"))
                .field(relationship("author", "people")),
        );
        let cms = cms(|config| config.collection(people).collection(posts)).await;
        let data = document! { "name": "Ann", "notes": "x" };
        let author = cms.create(Create::new("people", data)).await.unwrap()["id"].clone();
        let data = document! { "meta": { "note": "a", "author": author } };
        cms.create(Create::new("posts", data)).await.unwrap();
        for select in ["", "(select: true)"] {
            let query =
                format!("{{ Posts{select} {{ docs {{ meta {{ author {{ name }} }} }} }} }}");
            let answer = ask(&cms, None, &query).await;
            let expected = json!([{ "meta": { "author": { "name": "Ann" } } }]);
            assert_eq!(answer.body["data"]["Posts"]["docs"], expected);
        }
    });
}

#[test]
fn lists_and_joins_take_odd_arguments() {
    run(async {
        let people = open("people").field(join("posts", "posts", "author"));
        let posts = open("posts")
            .versions(true)
            .read_versions_access(|_| true)
            .field(text("title"))
            .field(relationship("author", "people"));
        let cms = cms(|config| config.collection(people).collection(posts)).await;
        let person = Create::new("people", Document::new());
        let author = cms.create(person).await.unwrap()["id"].clone();
        for month in 1..=12 {
            let created_at = format!("2020-{month:02}-01T00:00:00.000Z");
            let title = format!("{month:02}");
            let data =
                document! { "author": author.clone(), "title": title, "createdAt": created_at };
            cms.create(Create::new("posts", data)).await.unwrap();
        }
        for name in ["Posts", "versionsPosts"] {
            for (args, limit, total, pages) in [
                ("limit: null", 10, 12, 2),
                ("pagination: null", 0, 12, 1),
                ("pagination: null, limit: 5", 5, 12, 3),
                ("pagination: false, limit: 5", 5, 5, 1),
            ] {
                let query = format!("{{ {name}({args}) {{ limit totalDocs totalPages }} }}");
                let answer = ask(&cms, None, &query).await;
                let expected = json!({ "limit": limit, "totalDocs": total, "totalPages": pages });
                assert_eq!(answer.body["data"][name], expected, "{query}");
            }
        }
        for (args, docs, has_next_page) in [
            ("", 12, false),
            ("(limit: null)", 12, true),
            ("(limit: null, count: true)", 12, true),
            ("(limit: 5)", 5, true),
        ] {
            let query = format!(
                "{{ People {{ docs {{ posts{args} {{ docs {{ id }} hasNextPage }} }} }} }}"
            );
            let answer = ask(&cms, None, &query).await;
            let posts = &answer.body["data"]["People"]["docs"][0]["posts"];
            assert_eq!(posts["docs"].as_array().unwrap().len(), docs, "{query}");
            assert_eq!(posts["hasNextPage"], has_next_page, "{query}");
        }
        for (sort, title) in [("title", "01"), ("-title", "12"), ("-title,id", "01")] {
            let query = format!(
                "{{ People {{ docs {{ posts(sort: \"{sort}\") {{ docs {{ title }} }} }} }} }}"
            );
            let answer = ask(&cms, None, &query).await;
            let posts = &answer.body["data"]["People"]["docs"][0]["posts"];
            assert_eq!(posts["docs"][0]["title"], title, "{query}");
        }
    });
}

#[test]
fn permissions_are_answered() {
    run(async {
        let posts = Collection::new("posts")
            .versions(false)
            .read_access(|_| true)
            .create_access(|_| cargohold::field("title").equals("a"))
            .update_access(|_| false)
            .field(text("title"))
            .field(text("secret").read_access(|_| false));
        let cms = cms(|config| config.collection(posts)).await;
        let query = "{ Access { canAccessAdmin posts {
            create { permission where } read { permission where } update { permission }
            fields { title { read { permission } update { permission } } secret { read { permission } } }
        } } }";
        let answer = ask(&cms, None, query).await;
        let allowed = json!({ "permission": true });
        let expected = json!({
            "canAccessAdmin": false,
            "posts": {
                "create": { "permission": true, "where": { "title": { "equals": "a" } } },
                "read": { "permission": true, "where": null },
                "update": null,
                "fields": {
                    "title": { "read": allowed, "update": null },
                    "secret": { "read": null },
                },
            },
        });
        assert_eq!(answer.body, json!({ "data": { "Access": expected } }));
    });
}

#[test]
fn introspection_is_limited() {
    run(async {
        let production = cms(|config| config).await;
        let answer = ask(&production, None, "{ __type(name: \"Post\") { name } }").await;
        assert!(message(&answer).starts_with("GraphQL introspection is not allowed"));

        let graphql = GraphqlConfig::new().disable_introspection_in_production(false);
        let cms = cms(|config| config.graphql(graphql)).await;
        let query = |levels: usize| {
            let (open, close) = ("fields { type { ", "} } ");
            format!(
                "{{ __schema {{ types {{ ...A }} }} }} fragment A on __Type {{ {} name {} }}",
                open.repeat(levels),
                close.repeat(levels)
            )
        };
        let answer = ask(&cms, None, &query(2)).await;
        assert!(answer.body["errors"].is_null(), "{}", answer.body["errors"]);
        let answer = ask(&cms, None, &query(3)).await;
        assert_eq!(message(&answer), "Maximum introspection depth exceeded");
    });
}
