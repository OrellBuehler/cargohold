use std::sync::Arc;

use cargohold_auth::{NewSession, create_auth_token, redeem_refresh_token};
use cargohold_contracts::{
    Authenticate, DocumentExt, Error, Req, Result, User, Value,
    db::{DbContext, FindOne},
    field, json,
};
use http::{HeaderMap, HeaderValue, header::AUTHORIZATION};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{
    IssueTokenArgs, OauthTokens, RefreshTokenArgs,
    seal::{seal, unseal},
};

#[derive(Serialize, Deserialize)]
struct LoginToken {
    token: String,
}

pub(super) fn host_of(address: &str) -> String {
    let Ok(url) = Url::parse(address) else {
        return address.into();
    };
    let host = url.host_str().filter(|host| !host.is_empty());
    match (host, url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.into(),
        (None, _) => address.into(),
    }
}

pub(super) async fn issue(args: IssueTokenArgs) -> Result<OauthTokens> {
    let req = &args.req;
    let user = req.user.as_ref();
    let user = user.ok_or_else(|| Error::unauthorized(&req.i18n))?;
    let slug = user.collection();
    let collection = req.cms.config.collection(slug);
    let auth = collection.and_then(|collection| Some((collection, collection.auth.get()?)));
    let (collection, auth) = auth.ok_or_else(|| Error::unauthorized(&req.i18n))?;
    if auth.disable_local_strategy.is_enabled() {
        return Err(Error::internal(format!(
            "MCP clients can't get Payload login tokens for the \"{slug}\" collection because its local strategy is disabled. Pass oauth.issue_token to the MCP plugin."
        )));
    }

    let find = FindOne::new(slug).filter(field("id").equals(user.id().map(Value::from)));
    let context = DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    };
    let user = req.cms.db.find_one(&context, find).await?;
    let mut user = user.ok_or_else(|| Error::unauthorized(&req.i18n))?;
    let email = user.get("email").and_then(Value::as_str).map(String::from);
    let session = NewSession {
        kind: Some("mcp".into()),
        label: Some(args.client_name),
        metadata: Some(json!({ "redirectHost": host_of(&args.redirect_uri) })),
    };
    let token = create_auth_token(req, collection, &mut user, email.as_deref(), session, true);
    let token = token.await?;
    Ok(OauthTokens {
        access_token: seal_token(req, token.token)?,
        expires_in: Some(auth.token_expiration),
        refresh_token: token.refresh_token,
    })
}

pub(super) async fn refresh(args: RefreshTokenArgs) -> Result<Option<OauthTokens>> {
    let RefreshTokenArgs {
        refresh_token,
        req,
        reuse_interval,
    } = args;
    let redeemed = redeem_refresh_token(&req, None, &refresh_token, reuse_interval).await?;
    let Some(redeemed) = redeemed else {
        return Ok(None);
    };
    Ok(Some(OauthTokens {
        access_token: seal_token(&req, redeemed.token)?,
        expires_in: redeemed
            .collection
            .auth
            .get()
            .map(|auth| auth.token_expiration),
        refresh_token: Some(redeemed.refresh_token),
    }))
}

pub(super) async fn authenticate(req: &Req, token: &str) -> Result<Option<User>> {
    let Some(LoginToken { token }) = unseal(req, "access", Some(token)) else {
        return Ok(None);
    };
    let Ok(token) = HeaderValue::from_str(&format!("JWT {token}")) else {
        return Ok(None);
    };
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, token);
    headers.insert("disableautologin", HeaderValue::from_static("true"));
    let args = Authenticate {
        headers: Arc::new(headers),
        can_set_headers: false,
    };
    let auth = &req.cms.operations.auth;
    Ok(auth.authenticate(req.clone(), args).await?.user)
}

fn seal_token(req: &Req, token: String) -> Result<String> {
    seal(req, "access", &LoginToken { token }, None)
}
