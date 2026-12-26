use std::env;

use cargohold::{
    Endpoint, LocalApi, Req, Response, Result, Update, document, field,
    js::{
        Header, Js, Prop, empty_response, hmac_sha256_hex, log, parse_json, read_text,
        text_response,
    },
    json, json_response,
};
use http::StatusCode;

pub fn paid() -> Endpoint {
    Endpoint::post("/paid", paid_handler)
}

async fn paid_handler(req: Req) -> Result<Response> {
    let body = read_text(&req).await?;
    let signature = hmac_sha256_hex(env::var("PAYMENT_SECRET").ok().truthy_or(""), &body);
    if !req.headers.header("x-signature").is(&signature) {
        return text_response(StatusCode::UNAUTHORIZED, "Wrong signature");
    }
    let event = parse_json(&body)?;
    if event.prop("type").is("payment.done") {
        req.cms
            .update(
                Update::new("orders", document! { "state": "paid" })
                    .filter(field("payment").equals(event.prop("data").prop("id").cloned())),
            )
            .await?;
    } else if event.prop("type").is("payment.failed") {
        log::warn(format!(
            "Payment {} failed",
            event.prop("data").prop("id").to_text()
        ));
    } else {
        return empty_response(StatusCode::NO_CONTENT);
    }
    json_response(StatusCode::OK, &json!({ "received": true }))
}
