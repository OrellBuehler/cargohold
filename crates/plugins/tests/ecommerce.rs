mod common;

use std::{
    env,
    sync::{Arc, Mutex},
};

use cargohold::{
    AccessArgs, Body, Cms, Collection, Config, Create, Db, Document, Error, FieldAccessArgs, Find,
    FindById, Id, LocalApi, Memory, Value,
    db::{DbContext, DropDatabase},
    document, group, handle,
    js::{Js, Prop, hmac_sha256_hex, now_ms},
    json, languages, mongodb,
    plugins::ecommerce::{
        ConfirmOrderArgs, Currencies, Currency, EcommerceAccess, EcommerceOptions,
        InitiatePaymentArgs, PaymentAdapter, ProductsOptions, StripeAdapterOptions,
        StripeEventArgs, ecommerce_plugin, stripe_adapter,
    },
    start, text,
};
use common::Fake;
use http::{Request, StatusCode};

const EMAIL: &str = "guest@example.com";
const VERSIONS: [&str; 2] = ["2025-06-30.preview", "2025-03-31.basil"];

type Shared<T> = Arc<Mutex<T>>;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn is_user(args: &AccessArgs) -> bool {
    args.req.user.is_some()
}

fn access() -> EcommerceAccess {
    EcommerceAccess::new()
        .admin_only_field_access(|args: FieldAccessArgs| args.req.user.is_some())
        .admin_or_published_status(|args: AccessArgs| is_user(&args))
        .is_admin(|_| false)
        .is_document_owner(|_| false)
}

fn options(method: PaymentAdapter) -> EcommerceOptions {
    let name = |mut collection: Collection| {
        collection.fields.insert(0, text("name").into());
        collection
    };
    EcommerceOptions::new()
        .access(access())
        .currencies(Currencies::new("USD", [Currency::usd(), Currency::eur()]))
        .payment_methods([method])
        .products(ProductsOptions::new().products_collection_override(name))
}

async fn cms(options: EcommerceOptions) -> Cms {
    cms_with(Memory, options).await
}

async fn cms_with(db: impl Into<Db>, options: EcommerceOptions) -> Cms {
    let config = Config::new("secret", db)
        .collection(Collection::new("users").auth(true))
        .plugin(ecommerce_plugin(options));
    start(config).await.unwrap()
}

async fn stripe(intent: &Shared<Value>) -> Fake {
    let intent = intent.clone();
    Fake::start(&VERSIONS, move |request| {
        let (line, body) = request.split_once(' ').unwrap();
        let mut intent = intent.lock().unwrap();
        match (line, body.split(['?', ' ']).next().unwrap()) {
            ("GET", "/v1/customers") => json!({ "data": [] }),
            ("POST", "/v1/customers") => json!({ "id": "cus_1" }),
            ("POST", "/v1/payment_intents") => {
                let form = body.split_once(' ').unwrap().1;
                let form: Document = url::form_urlencoded::parse(form.as_bytes())
                    .map(|(name, value)| (name.into(), value.into_owned().into()))
                    .collect();
                *intent = json!({
                    "amount": form["amount"].to_number(),
                    "client_secret": "pi_1_secret",
                    "currency": form["currency"].as_str().unwrap().to_lowercase(),
                    "customer": form["customer"],
                    "id": "pi_1",
                    "metadata": {
                        "cartID": form["metadata[cartID]"],
                        "cartItemsSnapshot": form["metadata[cartItemsSnapshot]"],
                        "shippingAddress": form["metadata[shippingAddress]"],
                    },
                    "status": "succeeded",
                });
                intent.clone()
            }
            _ => intent.clone(),
        }
    })
    .await
}

fn adapter(fake: &Fake) -> StripeAdapterOptions {
    StripeAdapterOptions::new()
        .secret_key("sk_test_1")
        .stripe_url(fake.url.as_str())
        .webhook_secret("whsec_1")
}

async fn post(cms: &Cms, path: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::post(format!("/api{path}")).header("content-type", "application/json");
    let request = request.body(Body::from(body.to_string().into_bytes()));
    answer(cms, request.unwrap()).await
}

async fn answer(cms: &Cms, request: Request<Body>) -> (StatusCode, Value) {
    let response = handle(cms, request).await;
    let status = response.status();
    let body = response.into_body().collect(usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn all(cms: &Cms, slug: &str) -> Vec<Document> {
    let find = Find::new(slug).depth(0).override_access(true);
    cms.find(find).await.unwrap().docs
}

async fn product(cms: &Cms, data: Document) -> Value {
    let create = Create::new("products", data).override_access(true);
    cms.create(create).await.unwrap()["id"].clone()
}

fn hat(inventory: i64) -> Document {
    document! {
        "inventory": inventory,
        "name": "Hat",
        "priceInUSD": 1500,
        "priceInUSDEnabled": true,
    }
}

async fn guest_cart(cms: &Cms, product: &Value, quantity: i64) -> (Value, Value) {
    let (status, body) = post(cms, "/carts", json!({ "currency": "USD", "items": [] })).await;
    assert_eq!(status, StatusCode::CREATED);
    let (id, secret) = (body["doc"]["id"].clone(), body["doc"]["secret"].clone());
    assert_eq!(secret.as_str().unwrap().len(), 40);
    let body = json!({ "item": { "product": product }, "quantity": quantity, "secret": secret });
    let path = format!("/carts/{}/add-item", id.to_text());
    let (status, body) = post(cms, &path, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["cart"]["subtotal"], 1500 * quantity);
    assert_eq!(body["cart"].prop("secret"), None);
    (id, secret)
}

struct Purchase {
    body: Value,
    cms: Cms,
    intent: Shared<Value>,
    product: Id,
}

impl Purchase {
    async fn start() -> Self {
        Self::start_with(Memory).await
    }

    async fn start_with(db: impl Into<Db>) -> Self {
        let intent = Shared::<Value>::default();
        let fake = stripe(&intent).await;
        let cms = cms_with(db, options(stripe_adapter(adapter(&fake)))).await;
        let product = product(&cms, hat(10)).await;
        let (cart, secret) = guest_cart(&cms, &product, 2).await;
        let body = json!({ "cartID": cart, "customerEmail": EMAIL, "secret": secret });
        let mut initiate = body.clone();
        initiate["shippingAddress"] = json!({ "city": "Bern" });
        let (status, answer) = post(&cms, "/payments/stripe/initiate", initiate).await;
        assert_eq!(status, StatusCode::OK);
        let expected = json!({
            "clientSecret": "pi_1_secret",
            "message": "Payment initiated successfully",
            "paymentIntentID": "pi_1",
        });
        assert_eq!(answer, expected);
        let requests = fake.requests();
        assert_eq!(
            requests[..2],
            [
                "GET /v1/customers?email=guest%40example.com",
                "POST /v1/customers email=guest%40example.com",
            ]
        );
        let mut body = body;
        body["paymentIntentID"] = "pi_1".into();
        Self {
            body,
            cms,
            intent,
            product: product.to_id(),
        }
    }

    fn confirm(&self) -> impl Future<Output = (StatusCode, Value)> + Send + 'static {
        let (cms, body) = (self.cms.clone(), self.body.clone());
        async move { post(&cms, "/payments/stripe/confirm-order", body).await }
    }

    async fn inventory(&self) -> Value {
        let find = FindById::new("products", self.product.clone()).override_access(true);
        self.cms.find_by_id(find).await.unwrap().unwrap()["inventory"].clone()
    }
}

async fn settle(purchase: Purchase, is_at_once: bool) {
    let mut first = tokio::spawn(purchase.confirm());
    let answers = match is_at_once {
        true => {
            let second = purchase.confirm().await;
            (first.await.unwrap(), second)
        }
        false => ((&mut first).await.unwrap(), purchase.confirm().await),
    };
    assert_eq!(answers.0.0, StatusCode::OK, "{answers:?}");
    assert_eq!(answers.0, answers.1);

    let cms = &purchase.cms;
    let (orders, transactions) = (all(cms, "orders").await, all(cms, "transactions").await);
    assert_eq!((orders.len(), transactions.len()), (1, 1));
    let (order, transaction) = (&orders[0], &transactions[0]);
    let body = &answers.0.1;
    assert_eq!(body["orderID"], order["id"]);
    assert_eq!(body["transactionID"], transaction["id"]);
    assert!(order.prop("amount").is(3000));
    assert_eq!(order["currency"], "USD");
    assert_eq!(order["customerEmail"], EMAIL);
    assert_eq!(order["shippingAddress"]["city"], "Bern");
    assert_eq!(order["status"], "processing");
    assert_eq!(order["transactions"], json!([transaction["id"]]));
    assert_eq!(transaction["cart"], purchase.body["cartID"]);
    assert_eq!(transaction["order"], order["id"]);
    assert_eq!(transaction["status"], "succeeded");
    let cart = &all(cms, "carts").await[0];
    assert!(cart["purchasedAt"].is_string());
    assert_eq!(cart["status"], "purchased");
    assert_eq!(purchase.inventory().await, 8);
}

#[test]
fn a_payment_is_settled_once() {
    run(async {
        settle(Purchase::start().await, true).await;
        settle(Purchase::start().await, false).await;
    });
}

#[test]
fn a_payment_is_settled_once_in_mongodb() {
    run(async {
        let url = env::var("MONGODB_URL").expect("MONGODB_URL points to a MongoDB replica set");
        let (server, options) = url.split_once("/?").unwrap();
        for is_at_once in [true, false] {
            let name = format!("cargohold_ecommerce_{}", now_ms());
            let purchase =
                Purchase::start_with(mongodb(format!("{server}/{name}?{options}"))).await;
            let cms = purchase.cms.clone();
            settle(purchase, is_at_once).await;
            let context = DbContext::default();
            cms.db.drop_database(&context, DropDatabase).await.unwrap();
        }
    });
}

#[test]
fn a_payment_that_does_not_fit_is_not_settled() {
    run(async {
        let mut purchase = Purchase::start().await;
        let refused = json!({ "message": "Error confirming order." });
        let changes: [(&str, Value); 4] = [
            ("amount", 1.into()),
            ("currency", "eur".into()),
            ("customer", "cus_2".into()),
            ("status", "processing".into()),
        ];
        for (name, value) in changes {
            let valid = std::mem::replace(&mut purchase.intent.lock().unwrap()[name], value);
            let (status, body) = purchase.confirm().await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{name}");
            assert_eq!(body, refused);
            purchase.intent.lock().unwrap()[name] = valid;
        }
        let valid = purchase.body.clone();
        purchase.body["customerEmail"] = "other@example.com".into();
        assert_eq!(purchase.confirm().await.1, refused);
        purchase.body = valid.clone();
        purchase.body["paymentIntentID"] = "pi_2".into();
        assert_eq!(purchase.confirm().await.1, refused);
        purchase.body = valid.clone();
        purchase.body["secret"] = "wrong".into();
        assert_eq!(purchase.confirm().await.0, StatusCode::NOT_FOUND);
        assert!(all(&purchase.cms, "orders").await.is_empty());
        assert_eq!(
            all(&purchase.cms, "transactions").await[0]["status"],
            "pending"
        );
        assert_eq!(purchase.inventory().await, 10);

        purchase.body = valid;
        assert_eq!(purchase.confirm().await.0, StatusCode::OK);
    });
}

fn cash(
    confirm: impl Fn(ConfirmOrderArgs, Value) -> Confirmed + Send + Sync + 'static,
) -> PaymentAdapter {
    let initiate = async |args: InitiatePaymentArgs| {
        let data = document! {
            "amount": args.cart["subtotal"],
            "cart": args.cart["id"],
            "customerEmail": args.customer_email,
            "items": args.cart["items"],
            "paymentMethod": "cash",
        };
        let create = Create::new(args.transactions_slug, data)
            .override_access(true)
            .req(&args.req);
        let transaction = args.req.cms.create(create).await?;
        Ok::<_, Error>(json!({ "message": "Pay later", "transactionID": transaction["id"] }))
    };
    let confirm = move |args: ConfirmOrderArgs| {
        let id = args.data["transactionID"].clone();
        confirm(args, id)
    };
    PaymentAdapter::new("cash", group("cash").field(text("note")), initiate, confirm)
}

type Confirmed = std::pin::Pin<Box<dyn Future<Output = Result<Value, Error>> + Send>>;

#[test]
fn an_order_is_confirmed_by_its_own_payment_method() {
    run(async {
        let settled = |args: ConfirmOrderArgs, id: Value| -> Confirmed {
            Box::pin(async move {
                let data = document! { "customerEmail": args.data["customerEmail"] };
                let order = args.finalize_order.call(data, &id).await?;
                Ok(json!({ "orderID": order["id"], "transactionID": id }))
            })
        };
        let unsettled = |_, id| -> Confirmed {
            Box::pin(async move { Ok(json!({ "orderID": 1, "transactionID": id })) })
        };
        let hidden_failure = |args: ConfirmOrderArgs, id: Value| -> Confirmed {
            Box::pin(async move {
                let result = args.finalize_order.call(Document::new(), &0.into()).await;
                assert!(result.is_err());
                Ok(json!({ "orderID": 1, "transactionID": id }))
            })
        };
        let twice = |args: ConfirmOrderArgs, id: Value| -> Confirmed {
            Box::pin(async move {
                args.finalize_order.call(Document::new(), &id).await?;
                args.finalize_order.call(Document::new(), &id).await?;
                Ok(json!({ "orderID": 1, "transactionID": id }))
            })
        };
        let other = |args: ConfirmOrderArgs, id: Value| -> Confirmed {
            Box::pin(async move {
                args.finalize_order.call(Document::new(), &id).await?;
                Ok(json!({ "orderID": 1, "transactionID": 99 }))
            })
        };
        let methods = [
            (cash(settled), StatusCode::OK),
            (cash(unsettled), StatusCode::INTERNAL_SERVER_ERROR),
            (cash(hidden_failure), StatusCode::INTERNAL_SERVER_ERROR),
            (cash(twice), StatusCode::INTERNAL_SERVER_ERROR),
            (cash(other), StatusCode::INTERNAL_SERVER_ERROR),
        ];
        for (method, expected) in methods {
            let cms = cms(options(method)).await;
            let product = product(&cms, hat(3)).await;
            let (cart, secret) = guest_cart(&cms, &product, 1).await;
            let mut body =
                json!({ "cartID": cart, "customerEmail": "Guest@example.com", "secret": secret });
            let (status, answer) = post(&cms, "/payments/cash/initiate", body.clone()).await;
            assert_eq!(status, StatusCode::OK);
            body["customerEmail"] = " guest@EXAMPLE.com ".into();
            body["transactionID"] = answer["transactionID"].clone();
            let (status, _) = post(&cms, "/payments/cash/confirm-order", body).await;
            assert_eq!(status, expected);
            if expected == StatusCode::OK {
                assert_eq!(all(&cms, "orders").await[0]["customerEmail"], EMAIL);
            }
        }
    });
}

#[test]
fn payments_start_only_for_carts_that_can_be_sold() {
    run(async {
        let never = |_, _| -> Confirmed { unreachable!() };
        let cms = cms(options(cash(never))).await;
        let initiate = async |cart: &Value, secret: &Value, email: Option<&str>| {
            let body = json!({ "cartID": cart, "customerEmail": email, "secret": secret });
            let (status, body) = post(&cms, "/payments/cash/initiate", body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            body
        };
        let rare = product(&cms, hat(1)).await;
        let free = product(&cms, document! { "name": "Sticker" }).await;
        let (cart, secret) = guest_cart(&cms, &rare, 2).await;
        let message = "A customer email is required to make a purchase.";
        assert_eq!(initiate(&cart, &secret, None).await["message"], message);
        let missing = initiate(&Value::Null, &secret, Some(EMAIL)).await;
        assert_eq!(missing["message"], "Cart ID is required.");
        assert_eq!(
            initiate(&cart, &secret, Some(EMAIL)).await,
            json!({ "message": {}, "cause": { "code": "OutOfStock", "codes": [rare] } })
        );

        let new_cart = async |data: Value| {
            let (_, body) = post(&cms, "/carts", data).await;
            (body["doc"]["id"].clone(), body["doc"]["secret"].clone())
        };
        let items = json!([{ "product": free, "quantity": 1 }]);
        let (cart, secret) = new_cart(json!({ "currency": "EUR", "items": items })).await;
        assert_eq!(
            initiate(&cart, &secret, Some(EMAIL)).await,
            json!({ "message": {}, "cause": { "code": "MissingPrice", "codes": [free, "EUR"] } })
        );
        let (cart, secret) = new_cart(json!({ "currency": "USD", "items": [] })).await;
        let message = "Cart is required and must contain at least one item.";
        assert_eq!(
            initiate(&cart, &secret, Some(EMAIL)).await["message"],
            message
        );
    });
}

#[test]
fn events_reach_the_handlers_of_the_adapter() {
    run(async {
        let intent = Shared::<Value>::default();
        let fake = stripe(&intent).await;
        let seen = Shared::<Vec<Value>>::default();
        let own = seen.clone();
        let adapter =
            adapter(&fake).webhook("payment_intent.succeeded", move |args: StripeEventArgs| {
                own.lock().unwrap().push(args.event["id"].clone());
            });
        let cms = cms(options(stripe_adapter(adapter))).await;
        let send = async |body: &str, secret: &str| {
            let time = (now_ms() / 1000.0).floor();
            let signature = hmac_sha256_hex(secret, format!("{time}.{body}"));
            let request = Request::post("/api/payments/stripe/webhooks")
                .header("stripe-signature", format!("t={time},v1={signature}"))
                .body(Body::from(body.as_bytes().to_vec()));
            answer(&cms, request.unwrap()).await
        };
        let received = json!({ "received": true });
        let event = json!({ "id": "evt_1", "type": "payment_intent.succeeded" }).to_string();
        assert_eq!(
            send(&event, "whsec_1").await,
            (StatusCode::OK, received.clone())
        );
        let other = json!({ "id": "evt_2", "type": "customer.created" }).to_string();
        assert_eq!(
            send(&other, "whsec_1").await,
            (StatusCode::OK, received.clone())
        );
        assert_eq!(
            send(&event, "wrong").await,
            (StatusCode::BAD_REQUEST, received)
        );
        assert_eq!(*seen.lock().unwrap(), ["evt_1"]);
    });
}

#[test]
fn the_collections_have_no_authors_and_only_the_languages_of_the_app() {
    run(async {
        let never = |_, _| -> Confirmed { unreachable!() };
        let mut config = Config::new("secret", Memory)
            .collection(Collection::new("users").auth(true))
            .plugin(ecommerce_plugin(options(cash(never))));
        config.settings.i18n.supported_languages = [languages::en(), languages::de()].into();
        let cms = start(config).await.unwrap();
        let names = [
            "addresses",
            "variants",
            "variantTypes",
            "variantOptions",
            "products",
            "carts",
            "orders",
            "transactions",
        ];
        for name in names {
            let collection = cms.config.collection(name).unwrap();
            let mut fields = collection.fields.iter();
            assert!(!fields.any(|field| matches!(field.name(), Some("createdBy" | "updatedBy"))));
        }
        let translations = &cms.config.i18n.translations;
        assert_eq!(translations["de"]["plugin-ecommerce"]["cart"], "Warenkorb");
        assert!(translations["en"].contains_key("plugin-ecommerce"));
        assert!(!translations.contains_key("fr"));
    });
}

#[test]
fn the_access_functions_are_required() {
    run(async {
        let plugin = ecommerce_plugin(EcommerceOptions::new());
        let error = start(Config::new("secret", Memory).plugin(plugin)).await;
        let message = error.err().unwrap().message.clone();
        assert!(message.contains("`admin_only_field_access`"), "{message}");
    });
}

#[test]
fn options_of_a_variant_that_are_text_are_not_found() {
    run(async {
        let never = |_, _| -> Confirmed { unreachable!() };
        let cms = cms(options(cash(never))).await;
        let product = product(&cms, hat(1)).await;
        let data = document! { "options": "x", "product": product };
        let create = Create::new("variants", data)
            .draft(true)
            .override_access(true);
        let error = cms.create(create).await.unwrap_err();
        assert_eq!(error.status, StatusCode::NOT_FOUND);
    });
}
