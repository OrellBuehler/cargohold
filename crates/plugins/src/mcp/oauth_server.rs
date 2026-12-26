use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold_contracts::{
    DocumentExt, Endpoint, Req, Response, Result, User, Value, json, json_response,
};
use cargohold_js::{WithHeader, empty_response, read_text};
use http::{Method, StatusCode, header::AUTHORIZATION};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::{Host, Url, form_urlencoded};

use super::{
    BuiltinOauth, ExchangeTokenArgs, IssueTokenArgs, McpOauth, OauthTokens, RefreshTokenArgs,
    Setup,
    access::can_use_mcp,
    login_token,
    oauth::{public_json, resource, url_path},
    seal::{seal, unseal},
};

pub(super) const AUTHORIZE_VIEW: &str = "/mcp/authorize";

const EXCHANGE: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const ACCESS_TOKEN: &str = "urn:ietf:params:oauth:token-type:access_token";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Client {
    pub name: String,
    #[serde(rename = "redirectURIs")]
    pub redirect_uris: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Consent {
    #[serde(rename = "clientID")]
    pub client_id: String,
    pub code_challenge: String,
    pub collection: String,
    #[serde(rename = "redirectURI")]
    pub redirect_uri: String,
    pub state: Option<String>,
    #[serde(rename = "userID")]
    pub user_id: Value,
}

impl Consent {
    pub fn is_for(&self, user: &User) -> bool {
        user.get("id") == Some(&self.user_id) && user.collection() == self.collection
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Code {
    #[serde(rename = "clientID")]
    client_id: String,
    code_challenge: String,
    #[serde(rename = "redirectURI")]
    redirect_uri: String,
    tokens: OauthTokens,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshToken {
    #[serde(rename = "clientID")]
    client_id: String,
    refresh_token: String,
}

struct Server<'a> {
    issuer: String,
    oauth: &'a BuiltinOauth,
    req: &'a Req,
    setup: &'a Setup,
}

struct Form(Vec<(String, String)>);

impl Form {
    fn parse(text: &str) -> Self {
        Self(
            form_urlencoded::parse(text.as_bytes())
                .into_owned()
                .collect(),
        )
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let named = self.0.iter().filter(move |(key, _)| key == name);
        named.map(|(_, value)| value.as_str())
    }

    fn get(&self, name: &str) -> Option<&str> {
        let mut pairs = self.0.iter();
        let (_, value) = pairs.find(|(key, _)| key == name)?;
        Some(value)
    }
}

pub(super) fn endpoints(setup: &Arc<Setup>) -> Vec<Endpoint> {
    let endpoint = |method: Method, path: &'static str| {
        let setup = setup.clone();
        let is_post = method == Method::POST;
        let handler = move |req: Req| {
            let setup = setup.clone();
            async move {
                let McpOauth::Builtin(oauth) = &setup.options.oauth else {
                    return empty_response(StatusCode::NOT_FOUND);
                };
                let server = Server {
                    issuer: format!("{}/oauth", resource(&setup, &req)?),
                    oauth,
                    req: &req,
                    setup: &setup,
                };
                match (path, is_post) {
                    ("jwks", _) => json_response(StatusCode::OK, &json!({ "keys": [] })),
                    ("register", _) => server.register().await,
                    ("authorize", false) => server.authorize().await,
                    ("authorize", true) => server.approve().await,
                    ("token", _) => server.token().await,
                    _ => server.metadata(),
                }
            }
        };
        Endpoint::new(method, format!("/mcp/oauth/{path}"), handler)
    };
    vec![
        endpoint(Method::GET, ".well-known/openid-configuration").without_auth(),
        endpoint(Method::GET, "jwks").without_auth(),
        endpoint(Method::POST, "register").without_auth(),
        endpoint(Method::GET, "authorize"),
        endpoint(Method::POST, "authorize"),
        endpoint(Method::POST, "token").without_auth(),
    ]
}

fn problem(error: &str) -> Result<Response> {
    json_response(StatusCode::BAD_REQUEST, &json!({ "error": error }))
}

fn redirect(location: &str) -> Result<Response> {
    empty_response(StatusCode::FOUND).with_header("Location", location)
}

fn query<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish()
}

fn redirect_to_client(address: &str, params: &[(&str, Option<&str>)]) -> Result<Response> {
    let Ok(mut url) = Url::parse(address) else {
        return problem("invalid_redirect_uri");
    };
    for (name, value) in params {
        let Some(value) = value.filter(|value| !value.is_empty()) else {
            continue;
        };
        let kept: Vec<_> = url
            .query_pairs()
            .into_owned()
            .filter(|(key, _)| key != name)
            .collect();
        let mut pairs = url.query_pairs_mut();
        pairs.clear().extend_pairs(kept).append_pair(name, value);
    }
    redirect(url.as_str())
}

fn is_valid_redirect(address: &str) -> bool {
    let Some(url) = Url::parse(address).ok().filter(|_| !address.contains('#')) else {
        return false;
    };
    match url.scheme() {
        "http" => match url.host() {
            Some(Host::Domain(name)) => name == "localhost",
            Some(Host::Ipv4(address)) => address.octets() == [127, 0, 0, 1],
            Some(Host::Ipv6(address)) => address.is_loopback(),
            None => false,
        },
        scheme => !["javascript", "data"].contains(&scheme),
    }
}

impl Server<'_> {
    fn browser_user(&self) -> Option<&User> {
        let user = self.req.user.as_ref();
        user.filter(|_| !self.req.headers.contains_key(AUTHORIZATION))
    }

    fn grant_types(&self) -> Vec<&'static str> {
        let mut types = vec!["authorization_code", "refresh_token"];
        if self.oauth.issue_token.is_some() && self.oauth.exchange_token.is_some() {
            types.push(EXCHANGE);
        }
        types
    }

    async fn issue_token(&self, args: IssueTokenArgs) -> Result<OauthTokens> {
        match &self.oauth.issue_token {
            Some(issue) => issue.call(args).await,
            None => login_token::issue(args).await,
        }
    }

    async fn refresh_token(
        &self,
        refresh_token: String,
        reuse_interval: Option<i64>,
    ) -> Result<Option<OauthTokens>> {
        let args = RefreshTokenArgs {
            refresh_token,
            req: self.req.clone(),
            reuse_interval,
        };
        match (&self.oauth.issue_token, &self.oauth.refresh_token) {
            (None, _) => login_token::refresh(args).await,
            (Some(_), Some(refresh)) => refresh.call(args).await,
            (Some(_), None) => Ok(None),
        }
    }

    fn metadata(&self) -> Result<Response> {
        let issuer = &self.issuer;
        public_json(&json!({
            "authorization_endpoint": format!("{issuer}/authorize"),
            "authorization_response_iss_parameter_supported": true,
            "code_challenge_methods_supported": ["S256"],
            "grant_types_supported": self.grant_types(),
            "id_token_signing_alg_values_supported": ["RS256"],
            "issuer": issuer,
            "jwks_uri": format!("{issuer}/jwks"),
            "registration_endpoint": format!("{issuer}/register"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "token_endpoint": format!("{issuer}/token"),
            "token_endpoint_auth_methods_supported": ["none"],
        }))
    }

    async fn register(&self) -> Result<Response> {
        let body = read_text(self.req).await.unwrap_or_default();
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        let addresses = body["redirect_uris"].as_array();
        let addresses: Option<Vec<String>> = addresses.and_then(|addresses| {
            let addresses = addresses.iter().map(|one| Some(one.as_str()?.to_owned()));
            addresses.collect()
        });
        let is_valid = |list: &Vec<String>| {
            !list.is_empty() && list.iter().all(|address| is_valid_redirect(address))
        };
        let Some(redirect_uris) = addresses.filter(is_valid) else {
            return problem("invalid_redirect_uri");
        };
        let name = body["client_name"].as_str().unwrap_or("An MCP client");
        let client = Client {
            name: name.into(),
            redirect_uris,
        };
        let registered = json!({
            "client_id": seal(self.req, "client", &client, None)?,
            "client_name": client.name,
            "grant_types": self.grant_types(),
            "redirect_uris": client.redirect_uris,
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        });
        json_response(StatusCode::CREATED, &registered)
    }

    fn view(&self, name: &str, value: &str) -> Result<Response> {
        let admin = &self.req.cms.config.routes.admin;
        let path = url_path(self.req, admin, AUTHORIZE_VIEW);
        redirect(&format!("{path}?{}", query([(name, value)])))
    }

    async fn authorize(&self) -> Result<Response> {
        let req = self.req;
        let params = Form::parse(req.uri.query().unwrap_or_default());
        let client_id = params.get("client_id").unwrap_or_default();
        let invalid = || self.view("error", "invalid-link");
        let Some(client) = unseal::<Client>(req, "client", Some(client_id)) else {
            return invalid();
        };
        let only = match client.redirect_uris.as_slice() {
            [only] => Some(only.as_str()),
            _ => None,
        };
        let address = params.get("redirect_uri").or(only);
        let is_known = |address: &&str| client.redirect_uris.iter().any(|known| known == address);
        let Some(redirect_uri) = address.filter(is_known) else {
            return invalid();
        };
        let challenge = params.get("code_challenge").unwrap_or_default();
        if params.get("response_type") != Some("code")
            || params.get("code_challenge_method") != Some("S256")
            || challenge.is_empty()
        {
            return invalid();
        }

        let Some(user) = self.browser_user() else {
            let config = &req.cms.config;
            let login = url_path(req, &config.routes.admin, &config.admin.routes.login);
            let here = req.uri.path_and_query();
            let here = here.map_or("/", |here| here.as_str());
            let here = cargohold_js::encode_uri_component(here);
            return redirect(&format!("{login}?redirect={here}"));
        };
        if !can_use_mcp(self.setup, req, None).await? {
            return self.view("error", "forbidden");
        }
        let consent = Consent {
            client_id: client_id.into(),
            code_challenge: challenge.into(),
            collection: user.collection().into(),
            redirect_uri: redirect_uri.into(),
            state: params.get("state").map(Into::into),
            user_id: user.id().map(Value::from).unwrap_or_default(),
        };
        self.view("consent", &seal(req, "consent", &consent, Some(20 * 60))?)
    }

    async fn approve(&self) -> Result<Response> {
        let req = self.req;
        let is_other = |name: &str, expected: &str| {
            let value = req.headers.get(name);
            value.is_some_and(|value| !value.is_empty() && value != expected)
        };
        if is_other("sec-fetch-dest", "document") || is_other("sec-fetch-site", "same-origin") {
            return empty_response(StatusCode::FORBIDDEN);
        }

        let form = Form::parse(&read_text(req).await?);
        let consent = unseal::<Consent>(req, "consent", form.get("consent"));
        let client = consent
            .as_ref()
            .and_then(|consent| unseal::<Client>(req, "client", Some(&consent.client_id)));
        let (Some(consent), Some(client), Some(user)) = (consent, client, self.browser_user())
        else {
            return self.view("error", "expired");
        };
        if !consent.is_for(user) {
            return self.view("error", "expired");
        }

        let issuer = ("iss", Some(self.issuer.as_str()));
        let state = ("state", consent.state.as_deref());
        if form.get("decision") != Some("allow") {
            let error = ("error", Some("access_denied"));
            return redirect_to_client(&consent.redirect_uri, &[error, issuer, state]);
        }
        if !can_use_mcp(self.setup, req, None).await? {
            return self.view("error", "forbidden");
        }

        let args = IssueTokenArgs {
            client_name: client.name,
            redirect_uri: consent.redirect_uri.clone(),
            req: req.clone(),
        };
        let code = Code {
            client_id: consent.client_id,
            code_challenge: consent.code_challenge,
            redirect_uri: consent.redirect_uri,
            tokens: self.issue_token(args).await?,
        };
        let sealed = seal(req, "code", &code, Some(60))?;
        let sealed = ("code", Some(sealed.as_str()));
        redirect_to_client(&code.redirect_uri, &[sealed, issuer, state])
    }

    async fn token(&self) -> Result<Response> {
        let form = Form::parse(&read_text(self.req).await?);
        let filled = |name: &str| form.get(name).filter(|value| !value.is_empty());
        let given = form.get("grant_type");
        let types = self.grant_types();
        let Some(grant_type) = types.into_iter().find(|known| given == Some(*known)) else {
            return problem(match filled("grant_type") {
                Some(_) => "unsupported_grant_type",
                None => "invalid_request",
            });
        };
        let needed: &[&str] = match grant_type {
            "authorization_code" => &["code", "code_verifier"],
            "refresh_token" => &["refresh_token"],
            _ => &["subject_token", "subject_token_type"],
        };
        let client_id = filled("client_id");
        let Some(client_id) =
            client_id.filter(|_| needed.iter().all(|name| filled(name).is_some()))
        else {
            return problem("invalid_request");
        };
        let tokens = match grant_type {
            "authorization_code" => self.redeem_code(client_id, &form).await?,
            "refresh_token" => self.refresh(client_id, &form).await?,
            _ => self.exchange(client_id, &form).await?,
        };
        let tokens = match tokens {
            Ok(tokens) => tokens,
            Err(error) => return problem(error),
        };

        let mut body = json!({ "access_token": tokens.access_token });
        if let Some(seconds) = tokens.expires_in {
            body["expires_in"] = seconds.into();
        }
        if grant_type == EXCHANGE {
            body["issued_token_type"] = ACCESS_TOKEN.into();
        }
        if let Some(refresh_token) = tokens.refresh_token {
            let token = RefreshToken {
                client_id: client_id.into(),
                refresh_token,
            };
            body["refresh_token"] = seal(self.req, "refresh", &token, None)?.into();
        }
        body["token_type"] = "Bearer".into();
        json_response(StatusCode::OK, &body).with_header("Cache-Control", "no-store")
    }

    async fn redeem_code(&self, client_id: &str, form: &Form) -> Result<Granted> {
        let refused = Ok(Err("invalid_grant"));
        let Some(code) = unseal::<Code>(self.req, "code", form.get("code")) else {
            return refused;
        };
        let address = form.get("redirect_uri");
        let verifier = Sha256::digest(form.get("code_verifier").unwrap_or_default());
        if code.client_id != client_id
            || address.is_some_and(|address| address != code.redirect_uri)
            || URL_SAFE_NO_PAD.encode(verifier) != code.code_challenge
        {
            return refused;
        }
        let refreshes = self.oauth.issue_token.is_none() || self.oauth.refresh_token.is_some();
        let tokens = match &code.tokens.refresh_token {
            Some(token) if refreshes => self.refresh_token(token.clone(), Some(0)).await?,
            _ => Some(code.tokens),
        };
        Ok(tokens.ok_or("invalid_grant"))
    }

    async fn refresh(&self, client_id: &str, form: &Form) -> Result<Granted> {
        let token = unseal::<RefreshToken>(self.req, "refresh", form.get("refresh_token"));
        let tokens = match token.filter(|token| token.client_id == client_id) {
            Some(token) => self.refresh_token(token.refresh_token, None).await?,
            None => None,
        };
        Ok(tokens.ok_or("invalid_grant"))
    }

    async fn exchange(&self, client_id: &str, form: &Form) -> Result<Granted> {
        let client = unseal::<Client>(self.req, "client", Some(client_id));
        let has = |name: &str| form.get(name).is_some();
        let (Some(client), Some(exchange)) = (client, &self.oauth.exchange_token) else {
            return Ok(Err("invalid_request"));
        };
        if has("actor_token") || has("actor_token_type") {
            return Ok(Err("invalid_request"));
        }
        let resource = resource(self.setup, self.req)?;
        let mut targets = form.all("resource").chain(form.all("audience"));
        if targets.any(|target| target != resource) {
            return Ok(Err("invalid_target"));
        }
        if form
            .get("requested_token_type")
            .is_some_and(|kind| kind != ACCESS_TOKEN)
        {
            return Ok(Err("invalid_request"));
        }
        if has("scope") {
            return Ok(Err("invalid_scope"));
        }
        let text = |name: &str| form.get(name).unwrap_or_default().to_owned();
        let args = ExchangeTokenArgs {
            client_name: client.name,
            req: self.req.clone(),
            subject_token: text("subject_token"),
            subject_token_type: text("subject_token_type"),
        };
        Ok(exchange.call(args).await?.ok_or("invalid_request"))
    }
}

type Granted = std::result::Result<OauthTokens, &'static str>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clients_register_only_safe_addresses() {
        for valid in [
            "https://example.com/callback",
            "http://localhost:3000/callback",
            "http://127.0.0.1/callback",
            "http://[::1]:80/callback",
            "cursor://anysphere.cursor-retrieval/oauth",
            "com.example.app:/callback",
        ] {
            assert!(is_valid_redirect(valid), "{valid}");
        }
        for invalid in [
            "http://example.com/callback",
            "https://example.com/callback#part",
            "javascript:alert(1)",
            "data:text/html,hi",
            "not a url",
        ] {
            assert!(!is_valid_redirect(invalid), "{invalid}");
        }
    }

    #[test]
    fn answers_keep_the_parameters_of_the_client() {
        let params = [("code", Some("a b")), ("state", None), ("iss", Some("x"))];
        let response = redirect_to_client("cursor://app/back?own=1&code=old", &params).unwrap();
        assert_eq!(
            response.headers()["location"],
            "cursor://app/back?own=1&code=a+b&iss=x"
        );
    }
}
