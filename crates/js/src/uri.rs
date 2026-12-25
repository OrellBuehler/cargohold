use std::fmt;

use crate::Js;

#[derive(Clone, Debug, Default)]
pub struct SearchParams(Vec<(String, String)>);

impl SearchParams {
    pub fn append(&mut self, name: impl Js, value: impl Js) {
        self.0.push((name.to_text(), value.to_text()));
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

pub fn encode_uri_component(value: impl Js) -> String {
    encode(&value.to_text(), |byte| b"-_.!~*'()".contains(&byte), "%20")
}

pub fn search_params(values: impl Js) -> String {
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
    params.to_string()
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
            search_params(json!({ "path": "/a b~", "id": 1, "none": null })),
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
}
