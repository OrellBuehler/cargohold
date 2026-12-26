use std::fmt;

use http::Uri;
use url::form_urlencoded;

use crate::{Js, OrNull};

#[derive(Clone, Debug, Default)]
pub struct SearchParams(Vec<(String, String)>);

impl SearchParams {
    pub fn append(&mut self, name: impl Js, value: impl Js) {
        self.0.push((name.to_text(), value.to_text()));
    }

    pub fn delete(&mut self, name: impl Js) {
        let name = name.to_text();
        self.0.retain(|(own, _)| *own != name);
    }

    pub fn set(&mut self, name: impl Js, value: impl Js) {
        let name = name.to_text();
        match self.0.iter().position(|(own, _)| *own == name) {
            Some(at) => {
                self.0[at].1 = value.to_text();
                let mut place = 0..;
                self.0
                    .retain(|(own, _)| place.next() <= Some(at) || *own != name);
            }
            None => self.0.push((name, value.to_text())),
        }
    }
}

impl fmt::Display for SearchParams {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let encode = |text: &str| encode(text, |byte| b"*-._".contains(&byte), "+");
        let pairs = self.0.iter();
        let pairs = pairs.map(|(name, value)| format!("{}={}", encode(name), encode(value)));
        formatter.write_str(&pairs.collect::<Vec<_>>().join("&"))
    }
}

fn encode(text: &str, is_kept: impl Fn(u8) -> bool, space: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b' ' => encoded.push_str(space),
            byte if byte.is_ascii_alphanumeric() || is_kept(byte) => encoded.push(byte.into()),
            byte => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

pub trait Query {
    fn query_param(&self, name: &str) -> OrNull<String>;
}

impl Query for Uri {
    fn query_param(&self, name: &str) -> OrNull<String> {
        let query = self.query().unwrap_or_default();
        let mut pairs = form_urlencoded::parse(query.as_bytes());
        let found = pairs.find(|(own, _)| own == name);
        OrNull(found.map(|(_, value)| value.into_owned()))
    }
}

impl Query for SearchParams {
    fn query_param(&self, name: &str) -> OrNull<String> {
        let found = self.0.iter().find(|(own, _)| own == name);
        OrNull(found.map(|(_, value)| value.clone()))
    }
}

pub fn encode_uri_component(value: impl Js) -> String {
    encode(&value.to_text(), |byte| b"-_.!~*'()".contains(&byte), "%20")
}

pub fn search_params(values: impl Js) -> SearchParams {
    let mut params = SearchParams::default();
    for (name, value) in values
        .to_json()
        .unwrap_or_default()
        .as_object()
        .into_iter()
        .flatten()
    {
        params.append(name, value);
    }
    params
}

pub fn escaped_html(text: impl Js) -> String {
    let mut safe = String::new();
    for letter in text.to_text().chars() {
        match letter {
            '"' => safe.push_str("&quot;"),
            '&' => safe.push_str("&amp;"),
            '\'' => safe.push_str("&#39;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            letter => safe.push(letter),
        }
    }
    safe
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn text_is_encoded_like_in_javascript() {
        assert_eq!(
            encode_uri_component("ä b/c'(d)*+"),
            "%C3%A4%20b%2Fc'(d)*%2B"
        );
        assert_eq!(encode_uri_component(None::<String>), "undefined");
        assert_eq!(
            search_params(json!({ "path": "/a b~", "id": 1, "none": null })).to_string(),
            "path=%2Fa+b%7E&id=1&none=null"
        );
        let mut params = SearchParams::default();
        params.append("a", 1);
        params.append("b", "x y");
        params.append("a", 2);
        assert_eq!(params.to_string(), "a=1&b=x+y&a=2");
        params.set("a", 3);
        params.set("c", true);
        assert_eq!(params.to_string(), "a=3&b=x+y&c=true");
    }

    #[test]
    fn parameters_of_an_address_are_read() {
        let uri = Uri::from_static("/api/posts?slug=a+b%C3%A4&page=1&page=2&empty");
        assert_eq!(uri.query_param("slug").as_deref(), Some("a bä"));
        assert_eq!(uri.query_param("page").as_deref(), Some("1"));
        assert_eq!(uri.query_param("empty").as_deref(), Some(""));
        assert_eq!(uri.query_param("none").to_text(), "null");
    }
}
