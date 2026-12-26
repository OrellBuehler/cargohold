use cargohold::{
    Document, EmailMessage, Endpoint, Find, LocalApi, Req, Response, Result, Select, Value, Where,
    document, field,
    js::{Js, Prop, encode_uri_component, log},
    json, json_response, read_data,
};
use http::StatusCode;

use crate::app::utilities::get_url::get_server_side_url;

pub fn endpoints() -> [Endpoint; 2] {
    [
        Endpoint::post("/guest-orders", send_link),
        Endpoint::post("/guest-orders/:id", read),
    ]
}

fn text(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

async fn find(req: &Req, find: Find) -> Result<Option<Document>> {
    let find = find.limit(1).override_access(true).req(req);
    Ok(req.cms.find(find).await?.docs.into_iter().next())
}

async fn send_link(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    if let (Some(email), Some(id)) = (text(req.data.prop("email")), text(req.data.prop("orderID")))
        && let Err(error) = send_link_to(&req, email, id).await
    {
        log::error(format!("Failed to send order access email: {error}"));
    }
    json_response(StatusCode::OK, &json!({ "success": true }))
}

async fn send_link_to(req: &Req, email: &str, id: &str) -> Result<()> {
    let filter = Where::all_of([field("id").equals(id), field("customerEmail").equals(email)]);
    let order = find(req, Find::new("orders").filter(filter).depth(0)).await?;
    let Some(token) = text(order.prop("accessToken")) else {
        return Ok(());
    };
    let id = order.prop("id").to_text();
    let url = format!(
        "{}/orders/{id}?email={}&accessToken={token}",
        get_server_side_url().to_text(),
        encode_uri_component(email),
    );
    let html = format!(
        r#"
        <h1>View Your Order</h1>
        <p>Click the link below to view your order details:</p>
        <p><a href="{url}">View Order #{id}</a></p>
        <p>Or copy and paste this URL into your browser:</p>
        <p>{url}</p>
        <p>This link will give you access to view your order details.</p>
      "#
    );
    let message = EmailMessage {
        to: vec![email.into()],
        subject: Some(format!("Access your order #{id}")),
        html: Some(html),
        ..EmailMessage::default()
    };
    req.cms.send_email(message).await?;
    Ok(())
}

async fn read(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let id = req.route_params.prop("id").to_text();
    let (email, token) = (
        text(req.data.prop("email")),
        text(req.data.prop("accessToken")),
    );
    let (Some(email), Some(token)) = (email, token) else {
        return json_response(StatusCode::OK, &json!({ "doc": null }));
    };
    let filter = Where::all_of([
        field("id").equals(id),
        field("accessToken").equals(token),
        field("customerEmail").equals(email),
    ]);
    let select = Select(document! {
        "amount": true,
        "currency": true,
        "items": true,
        "customerEmail": true,
        "customer": true,
        "status": true,
        "createdAt": true,
        "updatedAt": true,
        "shippingAddress": true,
    });
    let find_order = Find::new("orders").filter(filter).select(select).depth(2);
    let order = find(&req, find_order).await?;
    json_response(StatusCode::OK, &json!({ "doc": order }))
}
