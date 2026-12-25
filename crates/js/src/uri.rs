use crate::Js;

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
    let encode = |text: &str| encode(text, |byte| b"*-._".contains(&byte), "+");
    let values = values.to_json().unwrap_or_default();
    let pairs = values.as_object().into_iter().flatten();
    let pairs = pairs.map(|(key, value)| format!("{}={}", encode(key), encode(&value.to_text())));
    pairs.collect::<Vec<_>>().join("&")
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
    }
}
