use std::env;

use cargohold::{
    EmailMessage, Endpoint, Find, LocalApi, Req, Response, Result, Value, field,
    http::StatusCode,
    js::{
        Js, Prop, WithHeader, addresses, empty_response, read_json, read_text, set_response_header,
        text_response,
    },
    json, json_response,
};

pub fn contact() -> Endpoint {
    Endpoint::post("/contact", contact_handler)
}

async fn contact_handler(req: Req) -> Result<Response> {
    let data = read_json(&req).await?;
    req.cms
        .send_email(EmailMessage {
            reply_to: data.prop("email").string(),
            subject: data.prop("subject").truthy_or("Contact").string(),
            text: data.prop("message").string(),
            ..EmailMessage::default()
                .cc(["sales@example.com"])
                .to(addresses(env::var("CONTACT_ADDRESS").ok()))
        })
        .await?;
    json_response(StatusCode::OK, &json!({ "success": true }))
}

pub fn echo() -> Endpoint {
    Endpoint::post("/echo", echo_handler)
}

async fn echo_handler(req: Req) -> Result<Response> {
    text_response(StatusCode::OK, read_text(&req).await?).with_header("Content-Type", "text/plain")
}

pub fn home() -> Endpoint {
    Endpoint::get("/home", |_| {
        empty_response(StatusCode::FOUND).with_header("Location", "https://example.com")
    })
}

pub fn latest() -> Endpoint {
    Endpoint::get("/customers/:id/latest", latest_handler)
}

async fn latest_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .find(
            Find::new("orders")
                .limit(1)
                .sort("-createdAt")
                .filter(field("customer").equals(req.route_params.prop("id").cloned())),
        )
        .await?;
    set_response_header(&req, "x-order", source.docs.first().prop("number"))?;
    json_response(StatusCode::OK, &source.docs.first().defined_or(Value::Null))
}
