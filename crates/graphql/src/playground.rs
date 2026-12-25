use cargohold_contracts::{Req, Response, Result, json, to_json};
use http::{HeaderValue, StatusCode, header::CONTENT_TYPE};

use crate::endpoint::is_production;

const PAGE: &str = include_str!("playground.html");

pub async fn page(req: Req) -> Result<Response> {
    let config = &req.cms.config;
    let graphql = &config.graphql;
    let is_hidden = graphql.disable || graphql.disable_playground_in_production;
    if is_production() && is_hidden {
        let mut response = Response::new("Route Not Found".into());
        *response.status_mut() = StatusCode::NOT_FOUND;
        return Ok(response);
    }
    let routes = &config.routes;
    let options = json!({
        "canSaveConfig": false,
        "endpoint": format!("{}{}{}", config.base_path, routes.api, routes.graphql),
        "settings": { "request.credentials": "include" },
    });
    let options = String::from_utf8(to_json(&options)?)?.replace('<', "\\u003c");
    let mut response = Response::new(PAGE.replace("%OPTIONS%", &options).into());
    let html = HeaderValue::from_static("text/html; charset=utf-8");
    response.headers_mut().insert(CONTENT_TYPE, html);
    Ok(response)
}
