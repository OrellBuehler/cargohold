use std::{borrow::Cow, collections::BTreeMap};

use http::Method;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use url::{Position, Url};

const RESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub fn encode(text: &str) -> String {
    utf8_percent_encode(text, RESERVED).to_string()
}

pub fn encode_path(key: &str) -> String {
    key.split('/').map(encode).collect::<Vec<_>>().join("/")
}

pub fn encode_query<'a>(pairs: impl IntoIterator<Item = (Cow<'a, str>, Cow<'a, str>)>) -> String {
    let pairs = pairs.into_iter();
    let mut pairs: Vec<_> = pairs
        .map(|(name, value)| format!("{}={}", encode(&name), encode(&value)))
        .collect();
    pairs.sort_unstable();
    pairs.join("&")
}

pub fn hash(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn host(url: &Url) -> &str {
    &url[Position::BeforeHost..Position::AfterPort]
}

pub fn names_of(headers: &BTreeMap<String, String>) -> String {
    let names: Vec<_> = headers.keys().map(String::as_str).collect();
    names.join(";")
}

pub fn canonical_request(
    method: &Method,
    url: &Url,
    headers: &BTreeMap<String, String>,
    payload: &str,
) -> String {
    let lines = headers.iter().map(|(name, value)| {
        let words: Vec<_> = value.split_whitespace().collect();
        format!("{name}:{}\n", words.join(" "))
    });
    let lines: String = lines.collect();
    let query = encode_query(url.query_pairs());
    let (names, path) = (names_of(headers), url.path());
    format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{payload}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_encoded_once() {
        assert_eq!(
            encode_path("a b/ü'(1)*.png"),
            "a%20b/%C3%BC%27%281%29%2A.png"
        );
        let url = Url::parse("https://a.test/a%20b/%27%281%29.png").unwrap();
        assert_eq!(url.path(), "/a%20b/%27%281%29.png");
    }
}
