use std::fmt::Write;

use cargohold_contracts::{Document, SanitizedConfig, Value};

pub(crate) fn without_trailing_slash(path: &str) -> &str {
    match path.strip_suffix('/') {
        Some("") | None => path,
        Some(path) => path,
    }
}

fn format(config: &SanitizedConfig, route: &str, path: &str) -> String {
    let route = if route == "/" { "" } else { route };
    let address = match format!("{route}{path}") {
        address if address.is_empty() => "/".into(),
        address => address,
    };
    if !config.trailing_slash {
        return address;
    }
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let (path, rest) = address.split_at(end);
    if path.ends_with('/') {
        return address;
    }
    format!("{path}/{rest}")
}

pub(crate) fn admin(config: &SanitizedConfig, path: &str) -> String {
    format(config, &config.routes.admin, path)
}

pub(crate) fn api(config: &SanitizedConfig, path: &str) -> String {
    let base = without_trailing_slash(&config.base_path);
    let base = if base == "/" { "" } else { base };
    let route = &config.routes.api;
    let route = if route == "/" { "" } else { route };
    format(config, &format!("{base}{route}"), path)
}

pub(crate) fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'-' | b'.' | b'_' | b'~' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => {
                encoded.push(char::from(byte));
            }
            _ => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

pub(crate) fn query_string(params: &Document) -> String {
    let mut pairs = Vec::new();
    for (key, value) in params {
        collect(key.clone(), value, &mut pairs);
    }
    if pairs.is_empty() {
        return String::new();
    }
    format!("?{}", pairs.join("&"))
}

fn collect(key: String, value: &Value, pairs: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                collect(format!("{key}[{name}]"), value, pairs);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                collect(format!("{key}[{index}]"), value, pairs);
            }
        }
        Value::Null => pairs.push(format!("{}=", encode(&key))),
        Value::String(text) => pairs.push(format!("{}={}", encode(&key), encode(text))),
        value => pairs.push(format!("{}={}", encode(&key), encode(&value.to_string()))),
    }
}

pub(crate) fn safe_redirect<'a>(redirect_to: Option<&'a Value>, fallback: &'a str) -> &'a str {
    let Some(path) = redirect_to.and_then(Value::as_str).map(str::trim) else {
        return fallback;
    };
    let lower = path.to_ascii_lowercase();
    let is_ambiguous = lower.strip_prefix("/%").is_some_and(|rest| {
        let rest = rest.trim_start_matches("25");
        ["09", "0a", "0d", "2f", "5c"]
            .iter()
            .any(|code| rest.starts_with(code))
    });
    let is_unsafe = !path.starts_with('/')
        || path.chars().any(|c| c.is_ascii_control())
        || is_ambiguous
        || path.starts_with("//")
        || path.starts_with("/\\")
        || lower.starts_with("/javascript:")
        || lower.starts_with("/http");
    if is_unsafe { fallback } else { path }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{document, json};

    use super::*;

    #[test]
    fn queries_print_like_qs() {
        let params = document! { "where[title]": "a b", "tag": ["1", "2"], "page": 2 };
        assert_eq!(
            query_string(&params),
            "?where%5Btitle%5D=a%20b&tag%5B0%5D=1&tag%5B1%5D=2&page=2"
        );
        assert_eq!(query_string(&Document::new()), "");
    }

    #[test]
    fn redirects_stay_on_the_site() {
        for (address, expected) in [
            (
                "/admin/collections/posts?a=b",
                "/admin/collections/posts?a=b",
            ),
            ("https://example.com", "/admin"),
            ("//example.com", "/admin"),
            ("/\\example.com", "/admin"),
            ("/%2Fexample.com", "/admin"),
            ("/%252Fexample.com", "/admin"),
            ("/javascript:alert(1)", "/admin"),
            ("/https://example.com", "/admin"),
            ("/\texample.com", "/admin"),
        ] {
            assert_eq!(safe_redirect(Some(&json!(address)), "/admin"), expected);
        }
        assert_eq!(safe_redirect(None, "/admin"), "/admin");
    }
}
