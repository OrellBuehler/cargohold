use cargohold_contracts::{Document, Endpoint};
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

fn params(pattern: &str, path: &str) -> Option<Document> {
    let segments = |path: &str| -> Vec<_> {
        path.split('/')
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect()
    };
    let mut path = segments(path).into_iter();
    let mut params = Document::new();
    for expected in segments(pattern) {
        let actual = path.next();
        let Some(name) = expected.strip_prefix(':') else {
            if actual.as_deref() != Some(&expected) {
                return None;
            }
            continue;
        };
        match (name.strip_suffix('?'), actual) {
            (Some(_), None) => {}
            (name_without_mark, Some(actual)) => {
                let name = name_without_mark.unwrap_or(name);
                params.insert(name.into(), decode(&actual).into());
            }
            (None, None) => return None,
        }
    }
    path.next().is_none().then_some(params)
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Value, json};

    use super::*;

    #[test]
    fn paths_match_payload() {
        for (pattern, path, expected) in [
            ("/", "/", Some(json!({}))),
            ("/", "/1", None),
            ("/:id", "/a%20b", Some(json!({ "id": "a b" }))),
            ("/:id", "/1/versions", None),
            ("/:id/duplicate", "/1/duplicate", Some(json!({ "id": "1" }))),
            ("/access/:id?", "/access", Some(json!({}))),
            ("/access/:id?", "/access/1", Some(json!({ "id": "1" }))),
        ] {
            assert_eq!(
                params(pattern, path).map(Value::Object),
                expected,
                "{pattern}"
            );
        }
    }
}
