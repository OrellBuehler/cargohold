use cargohold_contracts::{Result, Value, js_number, json};

use crate::{Js, View};

pub fn add(left: impl Js, right: impl Js) -> Value {
    let is_text = |view: View| matches!(view, View::Text(_) | View::Array(_) | View::Object(_));
    match is_text(left.view()) || is_text(right.view()) {
        true => format!("{}{}", left.to_text(), right.to_text()).into(),
        false => js_number(left.to_number() + right.to_number()),
    }
}

pub fn parse_json(text: impl Js) -> Result<Value> {
    Ok(serde_json::from_str(&text.to_text())?)
}

pub fn stringify(value: impl Js) -> String {
    value
        .to_json()
        .map_or_else(|| "undefined".into(), |value| value.to_string())
}

fn pairs<T: Into<Value>>(value: impl Js, pick: impl Fn(Value, &Value) -> T) -> Value {
    match value.view() {
        View::Object(object) => object
            .iter()
            .map(|(key, value)| pick(key.as_str().into(), value))
            .collect(),
        View::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, value)| pick(index.to_string().into(), value))
            .collect(),
        _ => json!([]),
    }
}

pub fn keys(object: impl Js) -> Value {
    pairs(object, |key, _| key)
}

pub fn values(object: impl Js) -> Value {
    pairs(object, |_, value| value.clone())
}

pub fn entries(object: impl Js) -> Value {
    pairs(object, |key, value| json!([key, value]))
}

pub fn join_lists(lists: impl IntoIterator<Item = Option<Value>>) -> Value {
    lists
        .into_iter()
        .flat_map(|list| match list {
            Some(Value::Array(items)) => items,
            Some(Value::String(text)) => text
                .chars()
                .map(|letter| letter.to_string().into())
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}
