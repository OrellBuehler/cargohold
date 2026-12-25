use cargohold_contracts::{Document, Result, Value, js_number};

const FLAGS: [&str; 8] = [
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

pub(crate) fn pick(query: &Document, names: &[&str]) -> Result<Document> {
    let mut picked = Document::new();
    for name in names {
        let value = query.get(*name).cloned().map(|value| parse(name, value));
        if let Some(Some(value)) = value.transpose()? {
            picked.insert((*name).into(), value);
        }
    }
    Ok(picked)
}

fn parse(name: &str, value: Value) -> Result<Option<Value>> {
    Ok(match (name, &value) {
        (name, value) if FLAGS.contains(&name) => flag(value),
        (name, value) if NUMBERS.contains(&name) => value
            .as_str()
            .and_then(|number| number.trim().parse::<f64>().ok())
            .filter(|number| number.is_finite())
            .map(|number| js_number(number.trunc())),
        ("select" | "populate", _) => Some(with_flags(value)),
        ("sort", Value::String(sort)) => Some(sort.split(',').collect()),
        ("sort", Value::Array(_)) => Some(value),
        ("sort", _) => None,
        ("data" | "where", Value::String(json)) if !json.is_empty() => {
            Some(serde_json::from_str(json)?)
        }
        _ => Some(value),
    })
}

fn flag(value: &Value) -> Option<Value> {
    match value.as_str()? {
        "true" => Some(true.into()),
        "false" => Some(false.into()),
        _ => None,
    }
}

fn with_flags(value: Value) -> Value {
    match value {
        Value::Object(object) => object
            .into_iter()
            .map(|(key, value)| (key, with_flags(value)))
            .collect(),
        value => flag(&value).unwrap_or(value),
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;
    use crate::parse_query;

    #[test]
    fn only_known_parameters_are_read() {
        let query = parse_query(
            "limit=5&page=x&pagination=false&draft=1&sort=a,-b&overrideAccess=true&where={\"id\":{\"in\":[1]}}",
        );
        let names = ["limit", "page", "pagination", "draft", "sort", "where"];
        assert_eq!(
            Value::Object(pick(&query, &names).unwrap()),
            json!({
                "limit": 5,
                "pagination": false,
                "sort": ["a", "-b"],
                "where": { "id": { "in": [1] } },
            })
        );
    }
}
