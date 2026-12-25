use std::{collections::HashSet, mem};

use cargohold_contracts::{Document, FormState, Value};

pub(crate) fn from_form_state(state: &FormState) -> Document {
    let is_cleared = |path: &str| {
        path.match_indices('.').any(|(end, _)| {
            state.get(&path[..end]).is_some_and(|above| {
                above.rows.is_some()
                    && matches!(&above.value, Some(value) if value.is_null() || value.as_i64() == Some(0))
            })
        })
    };
    let mut entries = Vec::new();
    for (path, field) in state {
        if field.disable_form_data == Some(true) || is_cleared(path) {
            continue;
        }
        let count = field.value.as_ref().filter(|value| value.is_number());
        match (count, &field.rows) {
            (Some(count), Some(_)) => {
                if count.as_i64() == Some(0) {
                    entries.push((path.as_str(), Value::Array(Vec::new())));
                }
            }
            _ => {
                if let Some(value) = &field.value {
                    entries.push((path.as_str(), value.clone()));
                }
            }
        }
    }
    unflatten(entries)
}

fn unflatten(mut entries: Vec<(&str, Value)>) -> Document {
    const UNSUPPORTED: [&str; 3] = ["__proto__", "constructor", "prototype"];
    entries.sort_by_key(|(path, _)| path.encode_utf16().count());
    let mut empty_lists = HashSet::new();
    let mut root = Value::Object(Document::new());
    for (path, value) in entries {
        let segments: Vec<_> = path.split('.').collect();
        let is_stale = path
            .match_indices('.')
            .any(|(end, _)| empty_lists.contains(&path[..end]));
        if is_stale || segments.iter().any(|part| UNSUPPORTED.contains(part)) {
            continue;
        }
        if value.as_array().is_some_and(Vec::is_empty) {
            empty_lists.insert(path);
        }
        set(&mut root, &segments, value);
    }
    match root {
        Value::Object(document) => document,
        _ => Document::new(),
    }
}

fn set(target: &mut Value, segments: &[&str], value: Value) {
    let Some((first, rest)) = segments.split_first() else {
        *target = value;
        return;
    };
    let index = first.parse::<usize>().ok();
    if target.is_null() {
        *target = match index {
            Some(_) => Value::Array(Vec::new()),
            None => Value::Object(Document::new()),
        };
    }
    match (target, index) {
        (Value::Array(items), Some(index)) if index <= items.len() + 100_000 => {
            if items.len() <= index {
                items.resize(index + 1, Value::Null);
            }
            set(&mut items[index], rest, value);
        }
        (Value::Object(object), _) => {
            let mut child = object.get_mut(*first).map(mem::take).unwrap_or_default();
            set(&mut child, rest, value);
            object.insert((*first).into(), child);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{FieldState, Row, json};

    use super::*;

    fn state(entries: impl IntoIterator<Item = (&'static str, FieldState)>) -> FormState {
        let entries = entries.into_iter();
        entries.map(|(path, field)| (path.into(), field)).collect()
    }

    fn value(value: Value) -> FieldState {
        FieldState::new().value(value)
    }

    #[test]
    fn rows_come_back_from_their_fields() {
        let state = state([
            ("title", value(json!("One"))),
            (
                "array",
                value(json!(2)).rows([Row::new("a"), Row::new("b")]),
            ),
            ("array.1.id", value(json!("b"))),
            ("array.0.id", value(json!("a"))),
            ("array.0.text", value(json!("x"))),
            ("group", FieldState::new().disable_form_data(true)),
            ("group.name", value(json!(null))),
            ("missing", FieldState::new()),
        ]);
        assert_eq!(
            Value::Object(from_form_state(&state)),
            json!({
                "title": "One",
                "group": { "name": null },
                "array": [{ "id": "a", "text": "x" }, { "id": "b" }],
            })
        );
    }

    #[test]
    fn cleared_rows_stay_cleared() {
        let state = state([
            ("array", value(json!(0)).rows([])),
            ("array.0.id", value(json!("a"))),
            ("tags", value(json!([]))),
            ("tags.0", value(json!("old"))),
        ]);
        assert_eq!(
            Value::Object(from_form_state(&state)),
            json!({ "array": [], "tags": [] })
        );
    }

    #[test]
    fn a_plain_value_is_not_replaced_by_one_below_it() {
        let state = state([("a", value(json!("text"))), ("a.b", value(json!(1)))]);
        assert_eq!(
            Value::Object(from_form_state(&state)),
            json!({ "a": "text" })
        );
    }
}
