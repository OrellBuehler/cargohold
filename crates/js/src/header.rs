use cargohold_contracts::{Req, Result};
use http::{HeaderMap, HeaderName, HeaderValue, header::COOKIE};
use jiff::Timestamp;
use percent_encoding::percent_decode_str;

use crate::{Js, OrNull, Prop, time_of};

pub trait Header {
    fn header(&self, name: &str) -> OrNull<&str>;
    fn cookie(&self, name: &str) -> Option<String>;
    fn set_header(&mut self, name: impl Js, value: impl Js) -> Result<()>;
    fn add_header(&mut self, name: impl Js, value: impl Js) -> Result<()>;
}

impl Header for HeaderMap {
    fn header(&self, name: &str) -> OrNull<&str> {
        OrNull(self.get(name).and_then(|value| value.to_str().ok()))
    }

    fn cookie(&self, name: &str) -> Option<String> {
        let pairs = self.get(COOKIE)?.to_str().ok()?.split(';');
        let mut values = pairs.filter_map(|pair| {
            let pair = pair.trim_start_matches(' ');
            let (key, value) = pair.split_once('=').unwrap_or((pair, "true"));
            let value = (key == name).then(|| percent_decode_str(value).decode_utf8())?;
            value.ok().map(Into::into)
        });
        values.next_back()
    }

    fn set_header(&mut self, name: impl Js, value: impl Js) -> Result<()> {
        let (name, value) = pair(&name, &value)?;
        self.insert(name, value);
        Ok(())
    }

    fn add_header(&mut self, name: impl Js, value: impl Js) -> Result<()> {
        let (name, value) = pair(&name, &value)?;
        self.append(name, value);
        Ok(())
    }
}

fn pair(name: &impl Js, value: &impl Js) -> Result<(HeaderName, HeaderValue)> {
    let name = HeaderName::try_from(name.to_text())?;
    Ok((name, HeaderValue::try_from(value.to_text().trim())?))
}

pub fn headers(values: impl Js) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    let values = values.to_json().unwrap_or_default();
    for (name, value) in values.as_object().into_iter().flatten() {
        headers.add_header(name, value)?;
    }
    for pair in values.as_array().into_iter().flatten() {
        headers.add_header(pair.prop(0), pair.prop(1))?;
    }
    Ok(headers)
}

pub fn add_response_headers(req: &Req, headers: &HeaderMap) {
    req.response_headers.update(|own| {
        for (name, value) in headers {
            own.append(name, value.clone());
        }
    });
}

pub fn add_response_header(req: &Req, name: impl Js, value: impl Js) -> Result<()> {
    let (name, value) = pair(&name, &value)?;
    req.response_headers.update(|own| {
        own.append(name, value);
    });
    Ok(())
}

pub fn set_response_header(req: &Req, name: impl Js, value: impl Js) -> Result<()> {
    let (name, value) = pair(&name, &value)?;
    req.response_headers.update(|own| {
        own.insert(name, value);
    });
    Ok(())
}

pub fn generate_cookie(options: impl Js) -> String {
    let options = options.to_json();
    let option = |name: &str| options.prop(name).filter(|value| value.is_truthy());
    let mut cookie = format!(
        "{}={}",
        options.prop("name").to_text(),
        option("value").map(Js::to_text).unwrap_or_default()
    );
    if let Some(expires) = option("expires") {
        cookie += &format!("; Expires={}", http_date(time_of(expires)));
    }
    let same_site = option("sameSite");
    let secure = option("secure").is_some() || same_site.is("None");
    let texts = [
        ("Max-Age", option("maxAge").map(Js::to_text)),
        ("Domain", option("domain").map(Js::to_text)),
        ("Path", option("path").map(Js::to_text)),
        ("Secure", secure.then(|| "true".into())),
        ("HttpOnly", option("httpOnly").map(Js::to_text)),
        ("SameSite", same_site.map(Js::to_text)),
    ];
    for (name, value) in texts {
        if let Some(value) = value {
            cookie += &format!("; {name}={value}");
        }
    }
    cookie
}

fn http_date(time: f64) -> String {
    let date = Timestamp::from_millisecond(time as i64);
    match date.ok().filter(|_| !time.is_nan()) {
        Some(date) => date.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        None => "Invalid Date".into(),
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn cookies_look_like_payloads() {
        let cookie = generate_cookie(json!({
            "name": "payload-tenant",
            "expires": "1970-01-01T00:00:00.000Z",
            "path": "/",
            "returnCookieAsObject": false,
            "sameSite": "None",
            "value": "12",
        }));
        assert_eq!(
            cookie,
            "payload-tenant=12; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/; Secure=true; SameSite=None"
        );
        let cookie = generate_cookie(json!({ "name": "a", "maxAge": 60, "httpOnly": true }));
        assert_eq!(cookie, "a=; Max-Age=60; HttpOnly=true");
    }

    #[test]
    fn headers_are_read_and_changed() {
        let mut headers = headers(json!({ "Cookie": "a=1; b=x%20y; c", "X-Count": 2 })).unwrap();
        assert_eq!(headers.header("x-count"), OrNull(Some("2")));
        assert_eq!(headers.cookie("b").as_deref(), Some("x y"));
        assert_eq!(headers.cookie("c").as_deref(), Some("true"));
        assert_eq!(headers.cookie("d"), None);
        headers.add_header("X-Count", "3").unwrap();
        assert_eq!(headers.get_all("x-count").iter().count(), 2);
        headers.set_header("X-Count", 4).unwrap();
        assert_eq!(headers.get_all("x-count").iter().count(), 1);
        assert!(headers.set_header("X-Count", "a\nb").is_err());
    }
}
