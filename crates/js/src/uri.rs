use std::fmt;

use cargohold_contracts::{Error, Result, Value, json};

use http::Uri;
use url::form_urlencoded;

use crate::{Js, OrNull, Prop, View};

#[derive(Clone, Debug, Default)]
pub struct SearchParams(Vec<(String, String)>);

impl SearchParams {
    pub fn all(&self, name: impl Js) -> Value {
        let name = name.to_text();
        let pairs = self.0.iter().filter(|(own, _)| *own == name);
        pairs.map(|(_, value)| value.as_str()).collect()
    }

    pub fn entries(&self) -> Value {
        self.0.iter().map(|pair| json!(pair)).collect()
    }

    pub fn append_param(&mut self, name: impl Js, value: impl Js) {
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
    fn params(&self) -> SearchParams;

    fn query_param(&self, name: &str) -> OrNull<String> {
        let mut pairs = self.params().0.into_iter();
        let found = pairs.find(|(own, _)| own == name);
        OrNull(found.map(|(_, value)| value))
    }
}

impl Query for Uri {
    fn params(&self) -> SearchParams {
        self.query().unwrap_or_default().into()
    }
}

impl<Q: Query> Query for Option<Q> {
    fn params(&self) -> SearchParams {
        self.as_ref().map(Q::params).unwrap_or_default()
    }
}

impl Query for SearchParams {
    fn params(&self) -> SearchParams {
        self.clone()
    }
}

impl From<&str> for SearchParams {
    fn from(query: &str) -> Self {
        let pairs = form_urlencoded::parse(query.as_bytes());
        Self(
            pairs
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect(),
        )
    }
}

pub fn encode_uri_component(value: impl Js) -> String {
    encode(&value.to_text(), |byte| b"-_.!~*'()".contains(&byte), "%20")
}

pub fn encode_uri(value: impl Js) -> String {
    encode(
        &value.to_text(),
        |byte| b";/?:@&=+$,#-_.!~*'()".contains(&byte),
        "%20",
    )
}

pub fn decode_uri_component(value: impl Js) -> Result<String> {
    decode(&value.to_text(), "")
}

pub fn decode_uri(value: impl Js) -> Result<String> {
    decode(&value.to_text(), ";/?:@&=+$,#")
}

fn decode(text: &str, kept: &str) -> Result<String> {
    let malformed = || Error::internal("URI malformed").with_name("URIError");
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        if *first != b'%' {
            decoded.push(*first);
            continue;
        }
        let digits = after
            .get(..2)
            .and_then(|digits| str::from_utf8(digits).ok());
        let byte = digits
            .filter(|digits| !digits.as_bytes().contains(&b'+'))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .ok_or_else(malformed)?;
        rest = &after[2..];
        match kept.as_bytes().contains(&byte) {
            true => {
                decoded.push(b'%');
                decoded.extend(&after[..2]);
            }
            false => decoded.push(byte),
        }
    }
    String::from_utf8(decoded).map_err(|_| malformed())
}

pub fn search_params(values: impl Js) -> SearchParams {
    if let View::Text(text) = values.view() {
        return text.strip_prefix('?').unwrap_or(&text).into();
    }
    let mut params = SearchParams::default();
    let values = values.to_json().unwrap_or_default();
    for (name, value) in values.as_object().into_iter().flatten() {
        params.append_param(name, value);
    }
    for pair in values.list().into_iter().flatten() {
        params.append_param(pair.prop(0), pair.prop(1));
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
        params.append_param("a", 1);
        params.append_param("b", "x y");
        params.append_param("a", 2);
        assert_eq!(params.to_string(), "a=1&b=x+y&a=2");
        params.set("a", 3);
        params.set("c", true);
        assert_eq!(params.to_string(), "a=3&b=x+y&c=true");
    }

    #[test]
    fn text_is_decoded_like_in_javascript() {
        let decoded = |text: &str| decode_uri_component(text).unwrap();
        assert_eq!(decoded("%C3%A4%20b%2Fc'(d)+%f0%9f%98%80"), "ä b/c'(d)+😀");
        assert_eq!(decode_uri_component(None::<String>).unwrap(), "undefined");
        assert_eq!(decode_uri("a%20b%2Fc%3f%C3%A4").unwrap(), "a b%2Fc%3fä");
        assert_eq!(encode_uri("a b/ä?x=1&y=%"), "a%20b/%C3%A4?x=1&y=%25");
        for text in ["%", "%2", "%zz", "%+1", "%C3", "%ff", "%é"] {
            let error = decode_uri_component(text).unwrap_err();
            assert_eq!(
                (&*error.name, &*error.message),
                ("URIError", "URI malformed")
            );
        }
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
