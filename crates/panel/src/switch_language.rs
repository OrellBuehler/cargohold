use cargohold_contracts::{Error, Req, Result, Value};
use http::{HeaderValue, StatusCode, header::SET_COOKIE};

const YEAR: i64 = 60 * 60 * 24 * 365;

pub(crate) fn switch(req: &Req, language: &str) -> Result<Value> {
    let is_code = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_');
    if language.is_empty() || !language.chars().all(is_code) {
        return Err(Error::api("Invalid language", StatusCode::BAD_REQUEST));
    }
    let prefix = &req.cms.config.cookie_prefix;
    let cookie = format!("{prefix}-lng={language}; Path=/; Max-Age={YEAR}; SameSite=Lax");
    let cookie = HeaderValue::try_from(cookie)?;
    req.response_headers.update(|headers| {
        headers.append(SET_COOKIE, cookie);
    });
    Ok(Value::Null)
}
