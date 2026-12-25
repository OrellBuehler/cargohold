use cargohold::{Req, Response, Result, json, json_response};
use http::StatusCode;

pub fn post_global_handler(_: Req) -> Result<Response> {
    json_response(StatusCode::OK, &json!({}))
}
