use cargohold_auth::Keyring;
use cargohold_contracts::{Document, Req, Result, Value};
use cargohold_js::now_ms;
use serde::{Serialize, de::DeserializeOwned};

pub(super) fn seal(
    req: &Req,
    kind: &str,
    data: &impl Serialize,
    expires_in_seconds: Option<i64>,
) -> Result<String> {
    let mut sealed: Document = serde_json::from_value(serde_json::to_value(data)?)?;
    sealed.insert("type".into(), kind.into());
    if let Some(seconds) = expires_in_seconds {
        let expires = now_ms() as i64 + seconds * 1000;
        sealed.insert("exp".into(), expires.into());
    }
    let keyring = Keyring::of(&req.cms.config)?;
    keyring.encrypt(&serde_json::to_string(&sealed)?)
}

pub(super) fn unseal<T: DeserializeOwned>(req: &Req, kind: &str, value: Option<&str>) -> Option<T> {
    let value = value.filter(|value| value.starts_with("v1:"))?;
    let data = Keyring::of(&req.cms.config).ok()?.decrypt(value).ok()?;
    let data: Value = serde_json::from_str(&data).ok()?;
    let is_current = match data.get("exp").and_then(Value::as_f64) {
        Some(expires) => expires > now_ms(),
        None => true,
    };
    if data["type"] != kind || !is_current {
        return None;
    }
    serde_json::from_value(data).ok()
}
