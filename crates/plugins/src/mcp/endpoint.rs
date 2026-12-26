use std::{env, sync::Arc};

use cargohold_contracts::{Api, Error, Function, Req, Response, Result, json};
use http::{Method, StatusCode};

use super::{Setup, access::authorize, messages, oauth, server::Server};

pub(super) fn endpoint(setup: Arc<Setup>) -> Function<Req, Response> {
    Function::new(move |req: Req| {
        let setup = setup.clone();
        async move { serve(setup, req).await }
    })
}

pub(super) fn is_development() -> bool {
    env::var("NODE_ENV").is_ok_and(|mode| mode == "development")
}

fn override_access(req: &Req) -> Result<bool> {
    let refused = |message: &str| Err(Error::api(message, StatusCode::BAD_REQUEST));
    let Some(value) = req.query.get("overrideAccess") else {
        return Ok(false);
    };
    if !is_development() {
        return refused("MCP overrideAccess is only available in development.");
    }
    match value.as_str() {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => refused("MCP overrideAccess must be \"true\" or \"false\"."),
    }
}

async fn serve(setup: Arc<Setup>, req: Req) -> Result<Response> {
    let req = req.with(|parts| parts.api = Api::Mcp);
    let resource = oauth::resource(&setup, &req)?;
    req.context.set("mcp", json!({ "resource": resource }));
    let mcp = authorize(&setup, &req, override_access(&req)?, true).await?;
    let req = req.with(|parts| parts.user = mcp.user.clone());

    if setup.has_oauth() && req.user.is_none() {
        return oauth::challenge(&setup, &req);
    }
    if req.method == Method::GET {
        return messages::not_allowed();
    }

    let limit = setup.options.max_request_body_size;
    let limit = limit.unwrap_or(messages::DEFAULT_BODY_SIZE);
    let body = match req.body.take().collect(limit).await {
        Ok(body) => Ok(body.to_vec()),
        Err(error) if error.status == StatusCode::PAYLOAD_TOO_LARGE => Err(limit),
        Err(error) => return Err(error),
    };
    let headers = req.headers.clone();
    messages::serve(&headers, body, |era| Server::new(setup, mcp, req, era)).await
}
