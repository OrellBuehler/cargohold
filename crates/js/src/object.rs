use std::cmp::Ordering;

use cargohold_contracts::{Document, Result, Value, js_number, json};

use crate::{Js, View};

fn joined(left: &impl Js, right: &impl Js) -> Option<String> {
    let is_text = |view: View| matches!(view, View::Text(_) | View::Array(_) | View::Object(_));
    (is_text(left.view()) || is_text(right.view()))
        .then(|| format!("{}{}", left.to_text(), right.to_text()))
}

pub fn add(left: impl Js, right: impl Js) -> Value {
    match joined(&left, &right) {
        Some(text) => text.into(),
        None => js_number(left.to_number() + right.to_number()),
    }
}

pub fn sum_of(left: impl Js, right: impl Js) -> f64 {
    match joined(&left, &right) {
        Some(text) => text.to_number(),
        None => left.to_number() + right.to_number(),
    }
}

pub fn parse_json(text: impl Js) -> Result<Value> {
    Ok(serde_json::from_str(&text.to_text())?)
}

pub fn stringify(value: impl Js) -> String {
    value
        .to_json()
        .map_or_else(|| "undefined".into(), |value| in_order(value).to_string())
}

fn place_of(key: &str) -> u32 {
    let index = key.parse().ok().filter(|index: &u32| *index < u32::MAX);
    match index {
        Some(index) if index.to_string() == key => index,
        _ => u32::MAX,
    }
}

fn in_order(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut parts: Vec<_> = object.into_iter().collect();
            parts.sort_by_key(|(key, _)| place_of(key));
            let parts = parts.into_iter().map(|(key, value)| (key, in_order(value)));
            Value::Object(parts.collect())
        }
        Value::Array(items) => items.into_iter().map(in_order).collect(),
        value => value,
    }
}

fn pairs<T: Into<Value>>(value: impl Js, pick: impl Fn(Value, &Value) -> T) -> Value {
    match value.view() {
        View::Object(object) => {
            let mut parts: Vec<_> = object.iter().collect();
            parts.sort_by_key(|(key, _)| place_of(key));
            parts
                .into_iter()
                .map(|(key, value)| pick(key.as_str().into(), value))
                .collect()
        }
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

pub fn empty_list(length: impl Js) -> Value {
    let length = length.to_number().max(0.0) as usize;
    vec![Value::Null; length].into()
}

pub fn without(object: impl Js, names: &[&str]) -> Document {
    let mut object = object.to_object();
    object.retain(|name, _| !names.contains(&name.as_str()));
    object
}

pub fn objects_mut(list: Option<&mut Value>) -> impl Iterator<Item = &mut Document> {
    let items = list.and_then(Value::as_array_mut);
    items.into_iter().flatten().filter_map(Value::as_object_mut)
}

pub fn sort_documents(list: &mut [Document], order: impl Fn(&Document, &Document) -> f64) {
    list.sort_by(|one, two| order(one, two).partial_cmp(&0.0).unwrap_or(Ordering::Equal));
}
