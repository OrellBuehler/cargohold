use cargohold::{
    Endpoint, Error, Find, LocalApi, Req, Response, Result, Value,
    http::StatusCode,
    js::{Js, Prop, WithHeader, join_lists, text_response},
    json,
};

pub fn download_orders() -> Endpoint {
    Endpoint::get("/orders.csv", download_orders_handler)
}

async fn download_orders_handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return Err(Error::forbidden(&req.i18n));
    }
    let source = req
        .cms
        .find(Find::new("orders").limit(1000).req(&req).sort("number"))
        .await?;
    let rows = source
        .docs
        .iter()
        .map(|order| {
            json!([
                order.prop("number").cloned(),
                order.prop("state").cloned(),
                order.prop("total").cloned()
            ])
            .join(";")
            .to_json()
        })
        .collect::<Value>();
    let csv = join_lists([Some(json!(["number;state;total"])), rows.to_json()]).join("\n");
    text_response(StatusCode::OK, &csv)
        .with_header("Content-Disposition", "attachment; filename=\"orders.csv\"")
        .with_header("Content-Type", "text/csv")
}
