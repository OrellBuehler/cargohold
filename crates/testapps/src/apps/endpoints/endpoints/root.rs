use cargohold::{Req, Response, Result, json, json_response};
use http::{HeaderValue, StatusCode};

pub fn get_user_handler(req: Req) -> Result<Response> {
    let email = req.user.as_ref().map(|user| &user["email"]);
    json_response(StatusCode::OK, &json!({ "email": email }))
}

pub fn get_user_without_auth_handler(req: Req) -> Result<Response> {
    let email = req.user.as_ref().map(|user| &user["email"]);
    json_response(StatusCode::OK, &json!({ "email": email }))
}

pub fn post_path_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({}))
}

pub fn get_path_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({ "message": "Hello, world!" }))
}

pub fn get_path_i18n_handler(req: Req) -> Result<Response> {
    let message = req.t("general:updatedSuccessfully");
    json_response(StatusCode::OK, &json!({ "message": message }))
}

pub fn get_root_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({ "message": "Hello, world!" }))
}

pub fn post_root_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({}))
}

pub fn options_custom_cors_handler(_: Req) -> Result<Response> {
    let body = json!({ "message": "Custom OPTIONS handler" });
    let mut response = json_response(StatusCode::OK, &body)?;
    let headers = response.headers_mut();
    for (name, value) in [
        ("access-control-allow-origin", "https://custom-domain.com"),
        ("access-control-allow-methods", "POST, GET, OPTIONS"),
        ("access-control-allow-headers", "X-Custom-Header"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    Ok(response)
}
