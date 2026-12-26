use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cargohold::{
    Body, Cms, Collection, Config, Create, DeleteById, Document, DocumentExt, Error, Find,
    LocalApi, Memory, UpdateById, Value, document, group, handle,
    js::{Js, Prop, hmac_sha256_hex, now_ms},
    json,
    plugins::stripe::{
        StripeOptions, StripeResource, StripeRest, StripeSync, StripeWebhookArgs, stripe_plugin,
    },
    start, text,
};
use http::{Request, StatusCode};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const ALL: usize = usize::MAX;

type Requests = Arc<Mutex<Vec<String>>>;

struct Fake {
    requests: Requests,
    url: String,
}

impl Fake {
    async fn start(answer: impl Fn(&str) -> Value + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Requests::default();
        let own = requests.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 8192];
                let length = stream.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let (head, body) = request.split_once("\r\n\r\n").unwrap();
                assert!(head.contains("authorization: Bearer sk_test_1"));
                assert!(head.contains("stripe-version: 2022-08-01"));
                let line = str::replace(head.lines().next().unwrap(), " HTTP/1.1", "");
                let line = format!("{line} {body}").trim().to_owned();
                let answer = answer(&line).to_string();
                own.lock().unwrap().push(line);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                    answer.len()
                );
                stream.write_all((head + &answer).as_bytes()).await.unwrap();
            }
        });
        Self { requests, url }
    }

    fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.requests.lock().unwrap())
    }
}

async fn cms(options: StripeOptions) -> Cms {
    let users = Collection::new("users").auth(true);
    let customers = Collection::new("customers").auth(true).field(text("name"));
    let products = Collection::new("products")
        .field(text("name"))
        .field(group("price").field(text("stripePriceID")));
    let mut config = Config::new("secret", Memory)
        .collections([users, customers, products])
        .plugin(stripe_plugin(options));
    config.settings.auth.password_hash_iterations = 100_000;
    config.settings.admin.user = Some("users".into());
    start(config).await.unwrap()
}

fn options(fake: &Fake) -> StripeOptions {
    StripeOptions::new()
        .logs(true)
        .rest(StripeRest::new().allowed_methods(["customers.list", "customers.nothing"]))
        .stripe_secret_key("sk_test_1")
        .stripe_url(fake.url.as_str())
        .stripe_webhooks_endpoint_secret("whsec_1")
        .sync([
            StripeSync::new("customers", StripeResource::Customers)
                .field("name", "name")
                .field("email", "email"),
            StripeSync::new("products", StripeResource::Products)
                .field("name", "name")
                .field("price.stripePriceID", "default_price"),
        ])
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn post(cms: &Cms, path: &str, headers: &[(&str, &str)], body: &str) -> (StatusCode, Value) {
    let mut request = Request::post(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let body = Body::from(body.as_bytes().to_vec());
    let response = handle(cms, request.body(body).unwrap()).await;
    let status = response.status();
    let body = response.into_body().collect(ALL).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[test]
fn documents_are_kept_the_same_in_stripe() {
    run(async {
        let fake = Fake::start(|request| match request {
            "POST /v1/products name=Broken" => json!({
                "error": { "type": "invalid_request_error", "message": "No such thing" },
            }),
            _ => json!({ "id": "prod_1" }),
        });
        let fake = fake.await;
        let cms = cms(options(&fake)).await;
        let create = |name: &str| {
            let data = document! { "name": name, "price": { "stripePriceID": "price_1" } };
            cms.create(Create::new("products", data).override_access(true))
        };
        let product = create("Red shoe").await.unwrap();
        assert_eq!(product["stripeID"], "prod_1");
        assert_eq!(product["skipSync"], false);
        assert_eq!(fake.requests(), ["POST /v1/products name=Red%20shoe"]);

        let error = create("Broken").await.unwrap_err();
        let expected = "Failed to create new 'products' resource in Stripe: No such thing";
        assert_eq!(error.message, expected);
        fake.requests();

        let id = product.id().unwrap();
        let data = document! { "name": "Blue shoe" };
        let update = UpdateById::new("products", id.clone(), data).override_access(true);
        let product = cms.update_by_id(update).await.unwrap();
        assert_eq!(product["skipSync"], false);
        assert_eq!(
            fake.requests(),
            ["POST /v1/products/prod_1 name=Blue%20shoe"]
        );

        let data = document! { "name": "Green shoe", "skipSync": true };
        let update = UpdateById::new("products", id.clone(), data).override_access(true);
        let product = cms.update_by_id(update).await.unwrap();
        assert_eq!(product["name"], "Green shoe");
        assert_eq!(product["skipSync"], false);
        assert!(fake.requests().is_empty());

        let delete = DeleteById::new("products", id).override_access(true);
        cms.delete_by_id(delete).await.unwrap();
        let expected = ["GET /v1/products/prod_1", "DELETE /v1/products/prod_1"];
        assert_eq!(fake.requests(), expected);
    });
}

#[test]
fn only_admins_reach_the_listed_methods() {
    run(async {
        let list = json!({ "data": [], "object": "list" });
        let own = list.clone();
        let fake = Fake::start(move |_| own.clone()).await;
        let cms = cms(options(&fake)).await;
        let mut tokens = Vec::new();
        for slug in ["users", "customers"] {
            let account = document! { "email": "a@example.com", "password": "long password" };
            let create = Create::new(slug, account.clone()).override_access(true);
            cms.create(create).await.unwrap();
            let body = Value::Object(account).to_string();
            let json = [("content-type", "application/json")];
            let (_, answer) = post(&cms, &format!("/api/{slug}/login"), &json, &body).await;
            tokens.push(format!("JWT {}", answer["token"].as_str().unwrap()));
        }
        fake.requests();
        let call = async |token: &str, method: &str| {
            let body = json!({ "stripeArgs": [{ "limit": 2 }], "stripeMethod": method });
            let headers = [
                ("authorization", token),
                ("content-type", "application/json"),
            ];
            post(&cms, "/api/stripe/rest", &headers, &body.to_string()).await
        };
        assert_eq!(call("", "customers.list").await.0, StatusCode::UNAUTHORIZED);
        let customer = call(&tokens[1], "customers.list").await;
        assert_eq!(customer.0, StatusCode::FORBIDDEN);
        let unlisted = call(&tokens[0], "customers.create").await;
        assert_eq!(unlisted.0, StatusCode::BAD_REQUEST);
        let unknown = call(&tokens[0], "customers.nothing").await;
        assert_eq!(unknown.0, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(fake.requests().is_empty());

        let (status, body) = call(&tokens[0], "customers.list").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({ "data": list, "status": 200 }));
        assert_eq!(fake.requests(), ["GET /v1/customers?limit=2"]);
    });
}

async fn send(cms: &Cms, event: Value) -> StatusCode {
    let body = event.to_string();
    let time = (now_ms() / 1000.0).floor();
    let signature = hmac_sha256_hex("whsec_1", format!("{time}.{body}"));
    let signature = format!("t={time},v1={signature}");
    let headers = [("stripe-signature", &*signature)];
    let (status, answer) = post(cms, "/api/stripe/webhooks", &headers, &body).await;
    assert_eq!(answer, json!({ "received": true }));
    status
}

async fn wait_for(cms: &Cms, slug: &str, is_ready: impl Fn(&[Document]) -> bool) {
    for _ in 0..200 {
        let find = Find::new(slug).override_access(true);
        if is_ready(&cms.find(find).await.unwrap().docs) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the documents in {slug} did not change");
}

#[test]
fn events_from_stripe_change_the_documents() {
    run(async {
        let fake = Fake::start(|_| json!({ "id": "price_1" })).await;
        let seen = Requests::default();
        let own = seen.clone();
        let handler = move |args: StripeWebhookArgs| {
            let own = own.clone();
            async move {
                let price = args
                    .stripe
                    .call("prices.retrieve", ["price_1".into()])
                    .await?;
                own.lock().unwrap().push(price.prop("id").to_text());
                Ok::<_, Error>(())
            }
        };
        let cms = cms(options(&fake).webhook("product.created", handler)).await;
        let product = |kind: &str, name: &str| {
            let object = json!({
                "default_price": "price_1",
                "id": "prod_1",
                "name": name,
                "object": "product",
            });
            json!({ "data": { "object": object }, "id": "evt_1", "type": kind })
        };
        assert_eq!(
            send(&cms, product("product.created", "Shoe")).await,
            StatusCode::OK
        );
        wait_for(&cms, "products", |docs| {
            docs.iter().any(|doc| {
                doc.prop("name").is("Shoe")
                    && doc.prop("stripeID").is("prod_1")
                    && doc.prop("price").prop("stripePriceID").is("price_1")
            })
        })
        .await;
        send(&cms, product("product.updated", "Boot")).await;
        wait_for(&cms, "products", |docs| {
            docs.len() == 1 && docs[0].prop("name").is("Boot")
        })
        .await;
        assert_eq!(*seen.lock().unwrap(), ["price_1"]);
        assert_eq!(fake.requests(), ["GET /v1/prices/price_1"]);
        send(&cms, product("product.deleted", "Boot")).await;
        wait_for(&cms, "products", <[_]>::is_empty).await;

        let account = document! {
            "email": "a@example.com",
            "password": "long password",
            "skipSync": true,
        };
        let create = Create::new("customers", account).override_access(true);
        cms.create(create).await.unwrap();
        let customer = json!({
            "email": "a@example.com",
            "id": "cus_1",
            "name": "Ada",
            "object": "customer",
        });
        let event = json!({
            "data": { "object": customer },
            "id": "evt_2",
            "type": "customer.created",
        });
        send(&cms, event).await;
        wait_for(&cms, "customers", |docs| {
            docs.len() == 1
                && docs[0].prop("name").is("Ada")
                && docs[0].prop("stripeID").is("cus_1")
        })
        .await;

        let headers = [("stripe-signature", "t=1,v1=00")];
        let (status, _) = post(&cms, "/api/stripe/webhooks", &headers, "{}").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn methods_are_named_one_by_one() {
    run(async {
        for methods in [vec![], vec!["customers.*"], vec![" "]] {
            let rest = StripeRest::new().allowed_methods(methods);
            let plugin = stripe_plugin(StripeOptions::new().rest(rest));
            let error = start(Config::new("secret", Memory).plugin(plugin)).await;
            let message = error.err().unwrap().message.clone();
            assert!(message.contains("non-empty allowedMethods array of exact method names"));
        }
    });
}
