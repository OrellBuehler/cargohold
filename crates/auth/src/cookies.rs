use cargohold_contracts::{Result, SameSite, SanitizedCollection, Settings};
use http::{HeaderMap, HeaderValue, header::COOKIE};

use crate::encoding::{http_date, now};

pub fn token_cookie(
    config: &Settings,
    collection: &SanitizedCollection,
    token: &str,
) -> Result<HeaderValue> {
    let seconds = collection
        .auth
        .get()
        .map_or(0, |auth| auth.token_expiration);
    cookie(config, collection, token, now() + seconds * 1000)
}

pub fn expired_cookie(config: &Settings, collection: &SanitizedCollection) -> Result<HeaderValue> {
    cookie(config, collection, "", now() - 1000)
}

fn cookie(
    config: &Settings,
    collection: &SanitizedCollection,
    token: &str,
    expires: i64,
) -> Result<HeaderValue> {
    let options = collection.auth.get().map(|auth| auth.cookies.clone());
    let options = options.unwrap_or_default();
    let mut cookie = format!(
        "{}-token={token}; Expires={}",
        config.cookie_prefix,
        http_date(expires)
    );
    if let Some(domain) = options.domain.filter(|domain| !domain.is_empty()) {
        cookie += &format!("; Domain={domain}");
    }
    cookie += "; Path=/";
    if options.secure || options.same_site == SameSite::None {
        cookie += "; Secure=true";
    }
    cookie += "; HttpOnly=true";
    cookie += match options.same_site {
        SameSite::Lax => "; SameSite=Lax",
        SameSite::None => "; SameSite=None",
        SameSite::Strict => "; SameSite=Strict",
        SameSite::Omitted => "",
    };
    Ok(cookie.try_into()?)
}

pub(crate) fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookies = headers.get(COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .filter_map(|pair| {
            let (key, value) = pair.trim_start_matches(' ').split_once('=')?;
            (key == name).then(|| decode(value))?
        })
        .next_back()
}

fn decode(value: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            let digits = std::str::from_utf8(&digits).ok()?;
            decoded.extend(crate::encoding::unhex(digits)?);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Auth, AuthCookies, Collection};

    use super::*;

    #[test]
    fn cookies_look_like_payloads() {
        let config = Settings::default();
        let users = |cookies| {
            let collection = Collection::new("users").auth(Auth::new().cookies(cookies));
            SanitizedCollection::from(collection)
        };
        let expired = cookie(&config, &users(AuthCookies::default()), "abc", 0).unwrap();
        assert_eq!(
            expired,
            "payload-token=abc; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/; HttpOnly=true; SameSite=Lax"
        );
        let cookies = AuthCookies {
            domain: Some("example.com".into()),
            same_site: SameSite::None,
            secure: false,
        };
        let expired = cookie(&config, &users(cookies), "", 0).unwrap();
        assert_eq!(
            expired,
            "payload-token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Domain=example.com; Path=/; Secure=true; HttpOnly=true; SameSite=None"
        );
    }

    #[test]
    fn cookies_are_read() {
        let mut headers = HeaderMap::new();
        let value = "a=1; payload-token=x%20y; other; b=%E0%A4";
        headers.insert(COOKIE, HeaderValue::from_static(value));
        assert_eq!(
            read_cookie(&headers, "payload-token").as_deref(),
            Some("x y")
        );
        assert_eq!(read_cookie(&headers, "b"), None);
        assert_eq!(read_cookie(&headers, "c"), None);
    }
}
