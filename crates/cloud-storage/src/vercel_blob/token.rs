use base64::{Engine, prelude::BASE64_STANDARD};
use cargohold_contracts::json;
use hmac::{Hmac, KeyInit, Mac};
use jiff::Timestamp;
use sha2::Sha256;

use crate::canonical::hex;

const LIFETIME: i64 = 30_000;

pub struct Permission<'a> {
    pub allow_overwrite: bool,
    pub max_age: u64,
    pub mime_type: &'a str,
    pub pathname: &'a str,
    pub size: u64,
}

pub fn store_of(token: &str) -> Option<String> {
    let (prefix, rest) = token.split_at_checked("vercel_blob_rw_".len())?;
    let (store, secret) = rest.split_once('_')?;
    let is_part = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric());
    let is_valid = prefix.eq_ignore_ascii_case("vercel_blob_rw_") && is_part(store);
    (is_valid && is_part(secret)).then(|| store.to_lowercase())
}

pub fn client_token(token: &str, now: Timestamp, permission: &Permission<'_>) -> String {
    let mut payload = json!({
        "addRandomSuffix": false,
        "cacheControlMaxAge": permission.max_age,
        "maximumSizeInBytes": permission.size,
        "pathname": permission.pathname,
        "validUntil": now.as_millisecond() + LIFETIME,
    });
    if !permission.mime_type.is_empty() {
        payload["allowedContentTypes"] = json!([permission.mime_type]);
    }
    if permission.allow_overwrite {
        payload["allowOverwrite"] = true.into();
    }
    let payload = BASE64_STANDARD.encode(payload.to_string());
    let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("any key length works");
    mac.update(payload.as_bytes());
    let signature = hex(&mac.finalize().into_bytes());
    let signed = BASE64_STANDARD.encode(format!("{signature}.{payload}"));
    let store = token.split('_').nth(3).unwrap_or_default();
    format!("vercel_blob_client_{store}_{signed}")
}
