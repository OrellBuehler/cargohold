use cargohold_contracts::{Document, Endpoint, Value};
use http::Method;

use crate::query::decode;

pub(crate) fn find<'a>(
    endpoints: impl IntoIterator<Item = &'a Endpoint>,
    method: &Method,
    path: &str,
) -> Option<(&'a Endpoint, Document)> {
    endpoints
        .into_iter()
        .filter(|endpoint| endpoint.method == *method)
        .find_map(|endpoint| Some((endpoint, params(&endpoint.path, path)?)))
}

struct Param<'a> {
    prefix: Option<char>,
    name: &'a str,
    is_wildcard: bool,
    modifier: Option<char>,
}

fn param(pattern: &str) -> Option<(Param<'_>, &str)> {
    let prefix = pattern.chars().next().filter(|first| "/.".contains(*first));
    let rest = &pattern[prefix.map_or(0, char::len_utf8)..];
    let (name, rest) = match rest.strip_prefix(':') {
        Some(rest) => {
            let end =
                rest.find(|character: char| !character.is_ascii_alphanumeric() && character != '_');
            rest.split_at(end.unwrap_or(rest.len()))
        }
        None => ("0", rest.starts_with("(.*)").then_some(rest)?),
    };
    let (is_wildcard, rest) = match rest.strip_prefix("(.*)") {
        Some(rest) => (true, rest),
        None => (false, rest),
    };
    let modifier = rest.chars().next().filter(|next| "?*+".contains(*next));
    let param = Param {
        prefix,
        name,
        is_wildcard,
        modifier,
    };
    Some((param, &rest[modifier.map_or(0, char::len_utf8)..]))
}

pub fn params(pattern: &str, path: &str) -> Option<Document> {
    let mut params = Vec::new();
    matches(pattern, path, &mut params).then(|| params.into_iter().rev().collect())
}

fn matches(pattern: &str, path: &str, params: &mut Vec<(String, Value)>) -> bool {
    if let Some((param, rest)) = param(pattern) {
        return matches_param(&param, rest, path, params)
            || matches!(param.modifier, Some('?' | '*')) && matches(rest, path, params);
    }
    let mut pattern = pattern.chars();
    let mut remaining = path.chars();
    match pattern.next() {
        None => matches!(path, "" | "/"),
        Some(expected) => {
            remaining
                .next()
                .is_some_and(|actual| actual.eq_ignore_ascii_case(&expected))
                && matches(pattern.as_str(), remaining.as_str(), params)
        }
    }
}

fn matches_param(
    param: &Param<'_>,
    rest: &str,
    path: &str,
    params: &mut Vec<(String, Value)>,
) -> bool {
    let value = match param.prefix {
        Some(prefix) => match path.strip_prefix(prefix) {
            Some(value) => value,
            None => return false,
        },
        None => path,
    };
    let is_list = matches!(param.modifier, Some('*' | '+'));
    let is_allowed = |character: char| {
        param.is_wildcard
            || is_list && param.prefix == Some(character)
            || !"/#?".contains(character) && !(character == '.' && param.prefix == Some('.'))
    };
    let longest = value
        .find(|character| !is_allowed(character))
        .unwrap_or(value.len());
    let mut ends: Vec<_> = value[..longest]
        .char_indices()
        .map(|(index, _)| index)
        .chain([longest])
        .filter(|end| *end > 0 || param.is_wildcard)
        .collect();
    if param.is_wildcard || is_list {
        ends.reverse();
    }
    ends.into_iter().any(|end| {
        let (text, after) = value.split_at(end);
        let parts = || text.split(param.prefix.unwrap_or('/'));
        if is_list && !param.is_wildcard && parts().any(str::is_empty) {
            return false;
        }
        if !matches(rest, after, params) {
            return false;
        }
        let value = if is_list {
            parts().map(decode).collect()
        } else {
            decode(text).into()
        };
        params.push((param.name.into(), value));
        true
    })
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn paths_match_payload() {
        for (pattern, path, expected) in [
            ("/", "/", Some(json!({}))),
            ("/", "/1", None),
            ("/:id", "/a%20b", Some(json!({ "id": "a b" }))),
            (
                "/:id",
                "/..%2Fusers%2Fme",
                Some(json!({ "id": "../users/me" })),
            ),
            ("/:id", "/", None),
            ("/:id", "/1/versions", None),
            ("/:id/duplicate", "/1/duplicate", Some(json!({ "id": "1" }))),
            ("/access/:id?", "/access", Some(json!({}))),
            ("/access/:id?", "/access/1", Some(json!({ "id": "1" }))),
            (
                "/Say-hello/:group/:name",
                "/say-Hello/a/b",
                Some(json!({ "group": "a", "name": "b" })),
            ),
            ("/files/:path*", "/files", Some(json!({}))),
            (
                "/files/:path*",
                "/files/a/b%20c",
                Some(json!({ "path": ["a", "b c"] })),
            ),
            ("/files/:path+", "/files", None),
            (
                "/files/:path+/raw",
                "/files/a/b/raw",
                Some(json!({ "path": ["a", "b"] })),
            ),
            (
                "/files/:path(.*)",
                "/files/a/b",
                Some(json!({ "path": "a/b" })),
            ),
            ("/files/(.*)", "/files/a/b", Some(json!({ "0": "a/b" }))),
            (
                "/:name.:extension",
                "/a.b.c",
                Some(json!({ "name": "a.b", "extension": "c" })),
            ),
            ("/export-:id", "/export-7", Some(json!({ "id": "7" }))),
            ("/docs", "/docs/", Some(json!({}))),
            ("/docs", "/docsx", None),
        ] {
            assert_eq!(
                params(pattern, path).map(Value::Object),
                expected,
                "{pattern} {path}"
            );
        }
    }
}
