use std::env;

use cargohold::{
    Cms, Count, Document, Endpoint, Error, FindById, LocalApi, QueueJob, Req, Response, Result,
    RunJobs, UpdateById, Value,
    http::StatusCode,
    js::{
        Assign, Fetch, Header, Held, Js, Map, Prop, Query, Shared, WithHeader, add, entries, fetch,
        keys, log, now_ms, run_async, stringify,
    },
    json, json_response,
};

use crate::apps::port_store::utilities::limit;

fn lock_token() -> Held<Option<Value>> {
    static TOKEN: Shared<Option<Value>> = Shared::new(|| Some(Value::Null));
    TOKEN.lock()
}

fn lock_expires() -> Held<Option<Value>> {
    static EXPIRES: Shared<Option<Value>> = Shared::new(|| Some(json!(0)));
    EXPIRES.lock()
}

fn lock_is_syncing() -> Held<Option<Value>> {
    static IS_SYNCING: Shared<Option<Value>> = Shared::new(|| Some(json!(false)));
    IS_SYNCING.lock()
}

fn lock_product_count() -> Held<Option<Value>> {
    static PRODUCT_COUNT: Shared<Option<Value>> = Shared::new(|| None);
    PRODUCT_COUNT.lock()
}

fn lock_rates() -> Held<Map> {
    static RATES: Shared<Map> = Shared::new(Map::default);
    RATES.lock()
}

fn lock_views() -> Held<Option<Value>> {
    static VIEWS: Shared<Option<Value>> = Shared::new(|| Some(json!({})));
    VIEWS.lock()
}

async fn get_token() -> Result<Option<Value>> {
    let token = lock_token();
    let expires = lock_expires();
    if token.is_truthy() && now_ms() < expires.to_number() {
        return Ok(token.clone());
    }
    drop(token);
    drop(expires);
    let response = fetch(
        Fetch::new(format!("{}/token", env::var("RATES_URL").ok().to_text()))
            .body(stringify(
                Document::new().with("key", env::var("RATES_KEY").ok()),
            ))
            .set("Content-Type", "application/json")
            .method("POST"),
    )
    .await?;
    if !response.is_ok() {
        return Err(Error::internal("No token").with_name("Error"));
    }
    let data = response.json()?;
    let mut token = lock_token();
    let mut expires = lock_expires();
    *token = data.prop("access_token").cloned();
    *expires = (now_ms() + (data.prop("expires_in").to_number() * 1000.0)).to_json();
    Ok(token.clone())
}

async fn get_rate(currency: Option<&Value>) -> Result<Option<Value>> {
    let rates = lock_rates();
    let cached = rates.get(currency).cloned();
    if cached.is_truthy() && cached.prop("until").to_number() > now_ms() {
        return Ok(cached.prop("value").cloned());
    }
    drop(rates);
    let response = fetch(
        Fetch::new(format!(
            "{}/rates/{}",
            env::var("RATES_URL").ok().to_text(),
            currency.to_text()
        ))
        .set(
            "Authorization",
            format!("Bearer {}", get_token().await?.to_text()),
        ),
    )
    .await?;
    let source = response.json()?;
    let mut rates = lock_rates();
    rates.set(
        currency,
        Document::new()
            .with("until", now_ms() + 3600000.0)
            .with("value", source.prop("value")),
    );
    Ok(source.prop("value").cloned())
}

async fn save_views(cms: &Cms) -> Result<()> {
    let views = lock_views();
    let views_now = views.clone();
    drop(views);
    for item in entries(&views_now).each().iter() {
        let product = cms
            .find_by_id(
                FindById::new("products", item.prop(0).to_id())
                    .depth(0)
                    .override_access(true),
            )
            .await?;
        cms.update_by_id(
            UpdateById::new(
                "products",
                item.prop(0).to_id(),
                Document::new().with(
                    "views",
                    add(product.prop("views").defined_or(0), item.prop(1)),
                ),
            )
            .override_access(true),
        )
        .await?;
        let mut views = lock_views();
        views.assign_at(&[&item.prop(0).to_text()], None::<Value>);
    }
    Ok(())
}

pub fn rate() -> Endpoint {
    Endpoint::get("/rates/:currency", rate_handler)
}

async fn rate_handler(req: Req) -> Result<Response> {
    let address = Js::split(&req.headers.header("x-forwarded-for"), ",")
        .prop(0)
        .trimmed()
        .truthy_or("unknown");
    let mut store = limit::lock_store();
    let source = limit::rate_limit(&mut store, address.as_ref(), Some(&json!(30)), None);
    if !source.prop("success").is_truthy() {
        return json_response(
            StatusCode::TOO_MANY_REQUESTS,
            &json!({ "error": "Too many requests" }),
        );
    }
    let currency = req.route_params.prop("currency").to_text().upper_case();
    drop(store);
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("currency", &currency)
            .with("value", get_rate(currency.to_json().as_ref()).await?),
    )
    .with_header("X-RateLimit-Remaining", source.prop("remaining").to_text())
}

pub fn view() -> Endpoint {
    Endpoint::post("/views/:id", view_handler)
}

async fn view_handler(req: Req) -> Result<Response> {
    let id = req.route_params.prop("id").to_text();
    let mut views = lock_views();
    let value = add(views.prop(&id.to_string()).truthy_or(0), 1);
    views.assign(&id.to_string(), value);
    if keys(&*views).length().to_number() > 20.0 {
        drop(views);
        save_views(&req.cms).await?;
    } else {
        drop(views);
    }
    let product_count = lock_product_count();
    let product_count_now = product_count.clone();
    drop(product_count);
    let value = match product_count_now {
        value if !value.is_nullish() => value,
        _ => Some(Value::from(
            req.cms
                .count(Count::new("products").override_access(true))
                .await?
                .total_docs,
        )),
    };
    let mut product_count = lock_product_count();
    let views = lock_views();
    *product_count = value;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("products", &*product_count)
            .with("views", views.prop(&id.to_string()).defined_or(0)),
    )
}

pub fn remind_now() -> Endpoint {
    Endpoint::post("/remind", remind_now_handler)
}

async fn remind_now_handler(req: Req) -> Result<Response> {
    if !req.user.prop("role").is("admin") {
        return json_response(StatusCode::FORBIDDEN, &json!({ "error": "Forbidden" }));
    }
    let days = req.uri.query_param("days").defined_or(7).to_number();
    let source = req
        .cms
        .queue(
            QueueJob::new()
                .input(Document::new().with("days", days))
                .override_access(true)
                .queue("daily")
                .task("remind"),
        )
        .await?;
    let result = json!(
        req.cms
            .run(RunJobs::new().override_access(true).queue("daily"))
            .await?
    );
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("result", &result)
            .with("taskSlug", source.prop("taskSlug")),
    )
}

pub fn sync() -> Endpoint {
    Endpoint::post("/sync", sync_handler)
}

async fn sync_handler(req: Req) -> Result<Response> {
    if !req.user.prop("role").is("admin") {
        return json_response(StatusCode::FORBIDDEN, &json!({ "error": "Forbidden" }));
    }
    let mut is_syncing = lock_is_syncing();
    if is_syncing.is_truthy() {
        return json_response(StatusCode::CONFLICT, &json!({ "error": "Already running" }));
    }
    *is_syncing = Some(Value::from(true));
    drop(is_syncing);
    if let Err(error) = run_async(async {
        let mut product_count = lock_product_count();
        let mut rates = lock_rates();
        rates.clear();
        *product_count = None;
        drop(product_count);
        drop(rates);
        for currency in json!(["EUR", "USD"]).each().iter() {
            get_rate(Some(currency)).await?;
        }
        save_views(&req.cms).await?;
        Ok(())
    })
    .await
    {
        log::error(error.to_string());
        let value = json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "error": "Failed" }),
        );
        let mut is_syncing = lock_is_syncing();
        *is_syncing = Some(Value::from(false));
        return value;
    }
    let mut is_syncing = lock_is_syncing();
    let rates = lock_rates();
    *is_syncing = Some(Value::from(false));
    json_response(StatusCode::OK, &Document::new().with("rates", rates.keys()))
}
