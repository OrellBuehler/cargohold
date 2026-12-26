use cargohold::{
    Value,
    js::{Js, hmac_sha256, md5, text_of},
};

pub fn sign_2(value: Option<&Value>, secret: Option<&Value>) -> Option<Value> {
    let signature = text_of(&hmac_sha256(secret, value), "base64url");
    Some(Value::from(format!("{}.{}", value.to_text(), signature)))
}

pub fn unsign(signed: Option<&Value>, secret: Option<&Value>) -> Option<Value> {
    let at = signed.last_index_of(".");
    if at < 0.0 {
        return Some(Value::Null);
    }
    let value = signed.slice(0, at);
    if sign_2(value.as_ref(), secret).is(signed) {
        value
    } else {
        Some(Value::Null)
    }
}

pub fn gravatar(email: Option<&Value>, size: Option<&Value>) -> Option<Value> {
    let size = size.defined_or(80);
    let hash = text_of(&md5(email.trimmed().lower_case()), "hex");
    Some(Value::from(format!(
        "https://www.gravatar.com/avatar/{}?s={}&d=mp",
        hash,
        size.to_text()
    )))
}
