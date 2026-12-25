use cargohold_contracts::{Document, Error, Result, Value, js_number};
use http::StatusCode;
use serde::de::DeserializeOwned;

const FLAGS: [&str; 9] = [
    "allSessions",
    "autosave",
    "draft",
    "trash",
    "overrideLock",
    "pagination",
    "flattenLocales",
    "publishAllLocales",
    "unpublishAllLocales",
];
const NUMBERS: [&str; 3] = ["depth", "limit", "page"];

pub(crate) fn pick<T: DeserializeOwned>(
    query: &Document,
    names: &[&str],
    fixed: Document,
) -> Result<T> {
    let mut picked = Document::new();
    for name in names {
        let value = query.get(*name).cloned().map(|value| parse(name, value));
        if let Some(Some(value)) = value.transpose()? {
            picked.insert((*name).into(), value);
        }
    }
    picked.extend(fixed);
    Ok(serde_json::from_value(picked.into())?)
}

fn parse(name: &str, value: Value) -> Result<Option<Value>> {
    Ok(match (name, value) {
        (name, value) if FLAGS.contains(&name) => flag(&value).map(Value::Bool),
        (name, value) if NUMBERS.contains(&name) => number(&value),
        ("select", value @ Value::Object(_)) => Some(with_flags(value)),
        ("populate", Value::Object(populate)) => Some(
            populate
                .into_iter()
                .filter(|(_, select)| select.is_object())
                .map(|(collection, select)| (collection, with_flags(select)))
                .collect(),
        ),
        ("joins", Value::Object(joins)) => Some(
            joins
                .into_iter()
                .map(|(path, join)| (path, parse_join(join)))
                .collect(),
        ),
        ("joins", Value::Bool(false)) => Some(false.into()),
        ("select" | "populate" | "joins", _) => None,
        ("sort", Value::String(sort)) => Some(sort.split(',').collect()),
        ("sort", Value::Array(sort)) if sort.iter().all(Value::is_string) => Some(sort.into()),
        ("sort", _) => None,
        ("selectedLocales", Value::String(locales)) => Some(locales.split(',').collect()),
        ("data" | "where", Value::String(json)) if json.is_empty() => None,
        ("data" | "where", Value::String(json)) => Some(serde_json::from_str(&json)?),
        ("data", value) => Some(value).filter(Value::is_object),
        (_, value) => Some(value).filter(|value| !value.is_null()),
    })
}

fn flag(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(value) => Some(*value),
        Value::String(value) if value == "true" => Some(true),
        Value::String(value) if value == "false" => Some(false),
        _ => None,
    }
}

fn number(value: &Value) -> Option<Value> {
    match value {
        Value::String(text) => text.trim().parse().ok(),
        value => value.as_f64(),
    }
    .filter(|number: &f64| number.is_finite())
    .map(|number| js_number(number.trunc()))
}

fn with_flags(value: Value) -> Value {
    match value {
        Value::Object(object) => object
            .into_iter()
            .map(|(key, value)| (key, with_flags(value)))
            .collect(),
        value => flag(&value).map_or(value, Value::Bool),
    }
}

fn parse_join(join: Value) -> Value {
    if flag(&join) == Some(false) {
        return false.into();
    }
    let Value::Object(mut join) = join else {
        return Value::Object(Document::new());
    };
    let count = join.get("count").and_then(flag).unwrap_or_default();
    join.insert("count".into(), count.into());
    for name in ["limit", "page"] {
        if let Some(value) = join.shift_remove(name).as_ref().and_then(number) {
            join.insert(name.into(), value);
        }
    }
    join.retain(|_, value| value.as_str() != Some(""));
    join.into()
}

pub(crate) fn parse_locales(query: &Document) -> Result<Option<Value>> {
    let is_named = |locale: &Value| locale.as_str().is_some_and(|locale| !locale.is_empty());
    match query.get("locale") {
        None => Ok(None),
        Some(Value::Array(locales)) if !locales.is_empty() && locales.iter().all(is_named) => {
            Ok(Some(locales.clone().into()))
        }
        Some(locale) if is_named(locale) => Ok(Some(locale.clone())),
        Some(_) => Err(Error::api(
            "Validation requires a locale.",
            StatusCode::BAD_REQUEST,
        )),
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{Find, document, json};

    use super::*;
    use crate::parse_query;

    #[test]
    fn only_known_parameters_are_read() {
        let query = parse_query(
            "limit=5&page=x&pagination=false&draft=1&sort=a,-b&overrideAccess=true&where={\"id\":{\"in\":[1]}}\
            &select[title]=true&select[group][text]=false&populate[posts][title]=true&populate[pages]=true\
            &joins[posts][limit]=2&joins[posts][count]=true&joins[tags]=false",
        );
        let names = [
            "limit",
            "page",
            "pagination",
            "draft",
            "sort",
            "where",
            "select",
            "populate",
            "joins",
        ];
        let picked: Value = pick(&query, &names, document! { "collection": "posts" }).unwrap();
        assert_eq!(
            picked,
            json!({
                "collection": "posts",
                "limit": 5,
                "pagination": false,
                "sort": ["a", "-b"],
                "where": { "id": { "in": [1] } },
                "select": { "title": true, "group": { "text": false } },
                "populate": { "posts": { "title": true } },
                "joins": { "posts": { "count": true, "limit": 2 }, "tags": false },
            })
        );
        let find: Find = pick(&query, &names, Document::new()).unwrap();
        assert!(!find.pagination && !find.override_access);
    }

    #[test]
    fn values_from_a_json_body_are_read() {
        let body = document! { "depth": 0, "draft": true, "limit": "2.5", "data": { "a": 1 } };
        let picked: Value =
            pick(&body, &["depth", "draft", "limit", "data"], Document::new()).unwrap();
        assert_eq!(
            picked,
            json!({ "depth": 0, "draft": true, "limit": 2, "data": { "a": 1 } })
        );
    }

    #[test]
    fn locales_of_a_validation() {
        let locales =
            |query| parse_locales(&parse_query(query)).map_err(|error| error.message.clone());
        assert_eq!(locales("a=1"), Ok(None));
        assert_eq!(locales("locale=all"), Ok(Some("all".into())));
        assert_eq!(
            locales("locale=en&locale=de"),
            Ok(Some(json!(["en", "de"])))
        );
        for query in ["locale=", "locale=en&locale=", "locale[a]=en", "locale[]="] {
            assert_eq!(
                locales(query),
                Err("Validation requires a locale.".to_string()),
                "{query}"
            );
        }
    }
}
