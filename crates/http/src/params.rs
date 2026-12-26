use cargohold_contracts::{Document, Error, Result, Value, js_number};
use cargohold_fields::js::{is_number, is_truthy, to_number, to_text};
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

pub fn pick<T: DeserializeOwned>(query: &Document, names: &[&str], fixed: Document) -> Result<T> {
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

pub(crate) fn pick_for_collection<T: DeserializeOwned>(
    query: &Document,
    names: &[&str],
    fixed: Document,
) -> Result<T> {
    let mut query = query.clone();
    query.retain(|name, value| name != "depth" || value.as_str() != Some(""));
    for name in ["depth", "limit"] {
        if let Some(value) = query.get_mut(name)
            && !value.is_null()
            && !is_number(value)
        {
            *value = match name {
                "depth" => leading_integer(&to_text(value)).into(),
                _ => 0.into(),
            };
        }
    }
    pick(&query, names, fixed)
}

fn leading_integer(text: &str) -> i64 {
    let text = text.trim_start();
    let sign = usize::from(text.starts_with(['+', '-']));
    let digits = text[sign..].bytes().take_while(u8::is_ascii_digit).count();
    text[..sign + digits].parse().unwrap_or(0)
}

fn parse(name: &str, value: Value) -> Result<Option<Value>> {
    Ok(match (name, value) {
        (name, value) if FLAGS.contains(&name) => flag(&value).map(Value::Bool),
        (name, value) if NUMBERS.contains(&name) => number(&value),
        ("select", value) => selection(value),
        ("populate", Value::Object(populate)) => Some(
            populate
                .into_iter()
                .filter_map(|(collection, select)| Some((collection, selection(select)?)))
                .collect(),
        ),
        ("joins", Value::Object(joins)) => Some(
            joins
                .into_iter()
                .map(|(path, join)| (path, parse_join(join)))
                .collect(),
        ),
        ("joins", Value::Bool(false)) => Some(false.into()),
        ("populate" | "joins", _) => None,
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
    const MAX: f64 = 9_007_199_254_740_991.0;
    is_number(value).then(|| js_number(to_number(value).clamp(-MAX, MAX).trunc()))
}

fn selection(select: Value) -> Option<Value> {
    match select {
        Value::Object(_) | Value::Array(_) => Some(with_flags(select)),
        select => is_truthy(Some(&select)).then(|| Value::Object(Document::new())),
    }
}

fn with_flags(value: Value) -> Value {
    match value {
        Value::Object(object) => object
            .into_iter()
            .map(|(key, value)| (key, with_flags(value)))
            .collect(),
        Value::Array(items) => items
            .into_iter()
            .enumerate()
            .map(|(index, value)| (index.to_string(), with_flags(value)))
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
                "populate": { "posts": { "title": true }, "pages": {} },
                "joins": { "posts": { "count": true, "limit": 2 }, "tags": false },
            })
        );
        let find: Find = pick(&query, &names, Document::new()).unwrap();
        assert!(!find.pagination && !find.override_access);
    }

    #[test]
    fn odd_selections_are_read_like_in_javascript() {
        let read = |query: &str| -> Value {
            pick(
                &parse_query(query),
                &["select", "populate"],
                Document::new(),
            )
            .unwrap()
        };
        assert_eq!(read("select="), json!({}));
        assert_eq!(read("select=title"), json!({ "select": {} }));
        assert_eq!(
            read("select[]=title"),
            json!({ "select": { "0": "title" } })
        );
        assert_eq!(
            read("select[title]=false&select[title]=true"),
            json!({ "select": { "title": { "0": false, "1": true } } })
        );
        assert_eq!(
            read("populate[posts]=title&populate[pages]="),
            json!({ "populate": { "posts": {} } })
        );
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

    #[test]
    fn numbers_are_read_like_in_javascript() {
        let read = |query: &str| {
            let names = ["depth", "limit", "page"];
            let query = parse_query(query);
            let loose: Value = pick_for_collection(&query, &names, Document::new()).unwrap();
            let strict: Value = pick(&query, &names, Document::new()).unwrap();
            (loose, strict)
        };
        let same = |query, expected: Value| assert_eq!(read(query), (expected.clone(), expected));
        same("limit=0x5&depth= 2 ", json!({ "depth": 2, "limit": 5 }));
        same("limit[]=3&page=2.5", json!({ "limit": 3, "page": 2 }));
        same("page=x", json!({}));
        let zero = json!({ "depth": 0, "limit": 0 });
        assert_eq!(read("limit=&depth=x"), (zero.clone(), json!({})));
        assert_eq!(read("limit=1&limit=2&depth= "), (zero, json!({})));
        same("depth=", json!({}));
        let depth = |query| read(query).0["depth"].clone();
        let texts = ["depth=2[", "depth= 2.5;", "depth=2&depth=3", "depth=2px"];
        assert_eq!(texts.map(depth), [2, 2, 2, 2]);
        assert_eq!(["depth=-1x", "depth=-", "depth=[2"].map(depth), [-1, 0, 0]);
    }
}
