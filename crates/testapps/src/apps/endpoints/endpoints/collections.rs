use cargohold::{DocumentExt, Req, Response, Result, Value, json, json_response};
use http::StatusCode;

pub fn get_say_hello_joe_bloggs_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({ "message": "Hey Joey!" }))
}

pub fn get_say_hello_group_name_handler(req: Req) -> Result<Response> {
    let param = |name| req.route_params.text(name).unwrap_or_default();
    let message = format!("Hello {} @ {}", param("name"), param("group"));
    json_response(StatusCode::OK, &json!({ "message": message }))
}

pub fn get_say_hello_name_handler(req: Req) -> Result<Response> {
    let name = req.route_params.text("name").unwrap_or_default();
    let message = format!("Hello {name}!");
    json_response(StatusCode::OK, &json!({ "message": message }))
}

pub async fn post_whoami_handler(req: Req) -> Result<Response> {
    let body = req.body.take().collect(usize::MAX).await?;
    let data: Value = serde_json::from_slice(&body).unwrap_or_default();
    json_response(
        StatusCode::OK,
        &json!({ "name": data["name"], "age": data["age"] }),
    )
}
