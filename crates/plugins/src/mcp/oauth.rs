use std::sync::Arc;

use cargohold_contracts::{Error, Function, Req, Response, Result, Value, json, json_response};
use cargohold_js::{WithHeader, empty_response};
use http::StatusCode;
use url::Url;

use super::{McpOauth, Setup};

pub(super) fn url_path(req: &Req, route: &str, path: &str) -> String {
    let base = req.cms.config.base_path.trim_end_matches('/');
    format!("{base}{}{path}", route.trim_end_matches('/'))
}

pub(super) fn resource(setup: &Setup, req: &Req) -> Result<String> {
    let own = match &setup.options.oauth {
        McpOauth::Off => None,
        McpOauth::Builtin(oauth) => oauth.resource.as_ref(),
        McpOauth::External(oauth) => oauth.resource.as_ref(),
    };
    if let Some(own) = own {
        return Ok(own.call(req.clone()));
    }
    let config = &req.cms.config;
    let path = url_path(req, &config.routes.api, "/mcp");
    let base = match config.server_url.as_str() {
        "" => req.uri.to_string(),
        url => url.into(),
    };
    let url = Url::parse(&base).and_then(|base| base.join(&path));
    Ok(url
        .map_err(|_| Error::api("Invalid URL", StatusCode::INTERNAL_SERVER_ERROR))?
        .into())
}

fn quoted(value: &str) -> String {
    let mut quoted = String::from('"');
    for letter in value.chars() {
        match letter {
            '\\' | '"' => quoted.extend(['\\', letter]),
            ' '..='~' => quoted.push(letter),
            _ => quoted.push(' '),
        }
    }
    quoted + "\""
}

pub(super) fn challenge(setup: &Setup, req: &Req) -> Result<Response> {
    let message = req.t("error:unauthorized");
    let mut header = format!(
        "Bearer error=\"invalid_token\", error_description={}",
        quoted(&message)
    );
    if let McpOauth::External(oauth) = &setup.options.oauth
        && !oauth.scopes.is_empty()
    {
        header += &format!(", scope={}", quoted(&oauth.scopes.join(" ")));
    }
    let metadata = format!("{}/oauth-protected-resource", resource(setup, req)?);
    header += &format!(", resource_metadata={}", quoted(&metadata));
    let body = json!({ "error": "invalid_token", "error_description": message });
    json_response(StatusCode::UNAUTHORIZED, &body)
        .with_header("WWW-Authenticate", header)
        .with_header("Access-Control-Expose-Headers", "WWW-Authenticate")
}

pub(super) fn public_json(body: &Value) -> Result<Response> {
    json_response(StatusCode::OK, body)
        .with_header("Access-Control-Allow-Origin", "*")
        .with_header("Cache-Control", "no-store")
}

pub(super) fn metadata_endpoint(setup: Arc<Setup>) -> Function<Req, Response> {
    Function::new(move |req: Req| {
        let setup = setup.clone();
        async move { metadata(&setup, &req).await }
    })
}

async fn metadata(setup: &Setup, req: &Req) -> Result<Response> {
    let resource = resource(setup, req)?;
    let servers = match &setup.options.oauth {
        McpOauth::Off => return empty_response(StatusCode::NOT_FOUND),
        McpOauth::Builtin(_) => vec![format!("{resource}/oauth")],
        McpOauth::External(oauth) => match &oauth.authorization_servers {
            Some(servers) => servers.call(req.clone()).await?,
            None => Vec::new(),
        },
    };
    let mut body = json!({
        "authorization_servers": servers,
        "bearer_methods_supported": ["header"],
        "resource": resource,
    });
    if let McpOauth::External(oauth) = &setup.options.oauth
        && !oauth.scopes.is_empty()
    {
        body["scopes_supported"] = json!(oauth.scopes);
    }
    public_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_values_are_quoted() {
        assert_eq!(quoted("a \"b\" \\ é"), r#""a \"b\" \\  ""#);
    }
}
