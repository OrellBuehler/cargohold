pub mod rates;

use cargohold::{
    Create, Document, Endpoint, Error, Find, FindById, LocalApi, Req, Response, Result, UpdateById,
    Value, field,
    http::StatusCode,
    js::{
        Assign, Header, Js, Prop, add, now_ms, run, run_async, text_response, time_of,
        valid_iso_date,
    },
    json, json_response, read_data,
};

pub fn stats() -> Endpoint {
    Endpoint::get("/stats", stats_handler)
}

async fn stats_handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Unauthorized" }),
        );
    }
    let from = if req.query.prop("from").is_truthy() {
        time_of(req.query.prop("from"))
    } else {
        time_of(now_ms() - (((30.0 * 24.0) * 60.0) * 60000.0))
    };
    let source = req
        .cms
        .find(
            Find::new("orders")
                .limit(0)
                .filter(field("createdAt").greater_than(valid_iso_date(from)?))
                .override_access(true),
        )
        .await?;
    let by_status = run(|| {
        let mut all: Option<Value> = Some(json!({}));
        for order in &source.docs {
            all = run(|| {
                let mut entry: Option<Value> = all
                    .prop(&order.prop("status").to_text())
                    .defined_or(json!({ "count": 0, "total": 0 }));
                let value = add(entry.prop("count"), 1);
                entry.assign("count", value);
                let value = add(entry.prop("total"), order.prop("total"));
                entry.assign("total", value);
                all.assign(&order.prop("status").to_text(), &entry);
                all
            });
        }
        all
    });
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("from", valid_iso_date(from)?)
            .with("byStatus", &by_status),
    )
}

pub fn contact() -> Endpoint {
    Endpoint::post("/contact", contact_handler)
}

async fn contact_handler(mut req: Req) -> Result<Response> {
    req = read_data(&req).await?;
    let source = req.data.defined_or(json!({}));
    if !source.prop("name").is_truthy()
        || !source.prop("email").includes("@")
        || !source.prop("message").is_truthy()
    {
        return Err(Error::api(
            "Please fill in all fields",
            StatusCode::BAD_REQUEST,
        ));
    }
    let doc = req
        .cms
        .create(
            Create::new(
                "messages",
                Document::new()
                    .with("name", source.prop("name").trimmed())
                    .with("email", source.prop("email").lower_case())
                    .with("message", source.prop("message"))
                    .with(
                        "ip",
                        Js::split(&req.headers.header("x-forwarded-for"), ",").prop(0),
                    ),
            )
            .override_access(true)
            .req(&req),
        )
        .await?;
    json_response(
        StatusCode::CREATED,
        &Document::new()
            .with("success", true)
            .with("id", doc.prop("id")),
    )
}

pub fn cancel() -> Endpoint {
    Endpoint::post("/:id/cancel", cancel_handler)
}

async fn cancel_handler(req: Req) -> Result<Response> {
    let mut order: Option<Value> = None;
    if run_async(async {
        order = req
            .cms
            .find_by_id(
                FindById::new("orders", req.route_params.prop("id").to_id())
                    .user(req.user.clone())
                    .req(&req),
            )
            .await?
            .to_json();
        Ok(())
    })
    .await
    .is_err()
    {
        return text_response(StatusCode::NOT_FOUND, "Not found");
    }
    if ["sent", "cancelled"]
        .iter()
        .any(|item| order.prop("status").is(item))
    {
        return json_response(
            StatusCode::CONFLICT,
            &Document::new().with(
                "message",
                format!("Order is already {}", order.prop("status").to_text()),
            ),
        );
    }
    let updated = req
        .cms
        .update_by_id(
            UpdateById::new(
                "orders",
                req.route_params.prop("id").to_id(),
                Document::new()
                    .with("status", "cancelled")
                    .with("cancelledBy", req.user.prop("id")),
            )
            .req(&req)
            .override_access(true),
        )
        .await?;
    json_response(StatusCode::OK, &updated)
}
