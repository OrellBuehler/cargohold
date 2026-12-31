use std::sync::Arc;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold_auth::NewSession;
use cargohold_contracts::{
    Cms, Document, Error, Permission, Req, Result, SanitizedCollection, Value, json,
};

use crate::{Js, Prop, hmac_sha256, now_ms, sha256_hex, stringify};

type Collection<'a> = Option<&'a Arc<SanitizedCollection>>;

fn known(collection: Collection<'_>) -> Result<&Arc<SanitizedCollection>> {
    collection.ok_or_else(|| Error::internal("The collection of this login does not exist."))
}

pub fn payload_secret(cms: &Cms) -> String {
    let mut secret = sha256_hex(&*cms.config.secret);
    secret.truncate(32);
    secret
}

pub fn payload_cookie(cms: &Cms, collection: Collection<'_>, token: impl Js) -> Result<String> {
    let collection = known(collection)?;
    let cookie = cargohold_auth::token_cookie(&cms.config, collection, &token.to_text())?;
    Ok(cookie.to_str()?.into())
}

pub fn expired_payload_cookie(cms: &Cms, collection: Collection<'_>) -> Result<String> {
    let cookie = cargohold_auth::expired_cookie(&cms.config, known(collection)?)?;
    Ok(cookie.to_str()?.into())
}

pub async fn access_results(req: &Req) -> Result<Value> {
    let auth = &req.cms.operations.auth;
    let permissions = auth.permissions(req.clone(), Permission::new()).await?;
    Ok(json!(permissions))
}

pub fn extract_jwt(req: &Req) -> Option<String> {
    cargohold_auth::extract_token(req)
}

pub async fn create_auth_token(
    req: &Req,
    collection: Collection<'_>,
    options: Document,
) -> Result<Value> {
    let text = |name: &str| options.prop(name).string();
    let session = NewSession {
        kind: text("type"),
        label: text("label"),
        metadata: options.prop("metadata").cloned(),
    };
    let token = cargohold_auth::create_auth_token(
        req,
        known(collection)?,
        &mut options.prop("user").to_object(),
        options.prop("email").cloned(),
        session,
        options.prop("shouldCreateRefreshToken").is_truthy(),
    )
    .await?;
    let mut answer = json!({ "exp": token.exp, "token": token.token });
    for (name, value) in [("refreshToken", token.refresh_token), ("sid", token.sid)] {
        if let Some(value) = value {
            answer[name] = value.into();
        }
    }
    Ok(answer)
}

pub fn fields_to_sign(collection: Collection<'_>, options: Document) -> Result<Document> {
    let text = |name: &str| options.prop(name).string();
    Ok(cargohold_auth::fields_to_sign(
        known(collection)?,
        &options.prop("user").to_object(),
        options.prop("email").cloned(),
        text("sid").filter(|sid| !sid.is_empty()).as_deref(),
    ))
}

pub fn jwt_sign(fields: impl Js, secret: impl Js, expiration: impl Js) -> Value {
    let issued = (now_ms() / 1000.0).floor();
    let exp = (issued + expiration.to_number()) as i64;
    let token = signed(fields.to_object(), secret, issued as i64, exp);
    json!({ "exp": exp, "token": token })
}

fn signed(mut claims: Document, secret: impl Js, issued: i64, exp: i64) -> String {
    claims.insert("iat".into(), issued.into());
    claims.insert("exp".into(), exp.into());
    let header = json!({ "alg": "HS256", "authVersion": 1, "typ": "JWT" });
    let part = |text: String| URL_SAFE_NO_PAD.encode(text);
    let message = format!("{}.{}", part(stringify(header)), part(stringify(claims)));
    let signature = URL_SAFE_NO_PAD.encode(hmac_sha256(secret, &*message));
    format!("{message}.{signature}")
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn tokens_are_those_of_payload() {
        const PAYLOAD: &str = "eyJhbGciOiJIUzI1NiIsImF1dGhWZXJzaW9uIjoxLCJ0eXAiOiJKV1QifQ.eyJpZCI6MSwiY29sbGVjdGlvbiI6InVzZXJzIiwiZW1haWwiOiJkZXZAcGF5bG9hZGNtcy5jb20iLCJzaWQiOiJhYmMiLCJpYXQiOjE3MDAwMDAwMDAsImV4cCI6NDAwMDAwMDAwMH0.1VmGy08tVoZE7rfvoLzTgVVBvW8szTrd2UGhs8qD-jk";
        let claims = document! {
            "id": 1, "collection": "users", "email": "dev@payloadcms.com", "sid": "abc",
        };
        let secret = &sha256_hex("TEST_SECRET")[..32];
        assert_eq!(
            signed(claims, secret, 1_700_000_000, 4_000_000_000),
            PAYLOAD
        );
    }
}
