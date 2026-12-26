use cargohold_contracts::{Document, Error, Value, json};

use super::issue::Issue;
use crate::{Js, Prop, stringify_with};

const NAME: &str = "ZodError";

pub trait ZodError {
    fn issues(&self) -> Option<&Value>;

    fn error_json(&self) -> Option<Value> {
        self.issues()
            .map(|issues| json!({ "name": NAME, "message": stringify_with(issues, 2) }))
    }

    fn flatten_error(&self) -> Option<Value> {
        self.issues().map(|issues| {
            let (mut form, mut fields) = (Vec::new(), Document::new());
            for issue in &*issues.each() {
                let message = issue["message"].clone();
                match issue["path"].prop(0) {
                    Some(key) => add(fields.entry(key.to_text()), message),
                    None => form.push(message),
                }
            }
            json!({ "formErrors": form, "fieldErrors": fields })
        })
    }

    fn format_error(&self) -> Option<Value> {
        self.issues().map(|issues| {
            let mut root = json!({ "_errors": [] });
            for (path, message) in placed(issues, &[]) {
                let mut place = &mut root;
                for key in path.iter().filter(|key| *key != "_errors") {
                    place = place
                        .as_object_mut()
                        .expect("every place is an object")
                        .entry(key.to_text())
                        .or_insert_with(|| json!({ "_errors": [] }));
                }
                push(&mut place["_errors"], message);
            }
            root
        })
    }

    fn treeify_error(&self) -> Option<Value> {
        self.issues().map(|issues| {
            let mut root = json!({ "errors": [] });
            for (path, message) in placed(issues, &[]) {
                let mut place = &mut root;
                for key in &path {
                    let empty = || json!({ "errors": [] });
                    place = match key.as_u64() {
                        Some(at) => {
                            let at = at as usize;
                            let items = part(place, "items", json!([]));
                            let items = items.as_array_mut().expect("the items are a list");
                            if items.len() <= at {
                                items.resize(at + 1, Value::Null);
                            }
                            if items[at].is_null() {
                                items[at] = empty();
                            }
                            &mut items[at]
                        }
                        None => part(
                            part(place, "properties", json!({})),
                            &key.to_text(),
                            empty(),
                        ),
                    };
                }
                push(&mut place["errors"], message);
            }
            root
        })
    }

    fn prettify_error(&self) -> Option<String> {
        self.issues().map(|issues| {
            let mut issues = issues.each().into_owned();
            issues.sort_by_key(|issue| issue["path"].each().len());
            let mut lines = Vec::new();
            for issue in &issues {
                lines.push(format!("✖ {}", issue["message"].to_text()));
                let path = issue["path"].each();
                if !path.is_empty() {
                    lines.push(format!("  → at {}", dotted(&path)));
                }
            }
            lines.join("\n")
        })
    }
}

impl ZodError for Error {
    fn issues(&self) -> Option<&Value> {
        match self.name == NAME {
            true => self.data.as_ref()?.get("issues"),
            false => None,
        }
    }
}

impl<E: ZodError> ZodError for Option<E> {
    fn issues(&self) -> Option<&Value> {
        self.as_ref()?.issues()
    }
}

impl<E: ZodError> ZodError for &E {
    fn issues(&self) -> Option<&Value> {
        (*self).issues()
    }
}

pub fn error(issues: Vec<Issue>) -> Error {
    let issues: Value = issues.into_iter().map(Issue::finished).collect();
    Error::internal(stringify_with(&issues, 2))
        .with_name(NAME)
        .with_data(json!({ "issues": issues }))
}

pub fn listed<'v>(values: impl IntoIterator<Item = &'v Value>, separator: &str) -> String {
    let values = values.into_iter().map(|value| match value {
        Value::String(text) => format!("\"{text}\""),
        value => value.to_text(),
    });
    values.collect::<Vec<_>>().join(separator)
}

fn add(entry: serde_json::map::Entry<'_>, message: Value) {
    push(entry.or_insert_with(|| json!([])), message);
}

fn push(list: &mut Value, message: Value) {
    if let Some(list) = list.as_array_mut() {
        list.push(message);
    }
}

fn part<'v>(place: &'v mut Value, key: &str, empty: Value) -> &'v mut Value {
    place
        .as_object_mut()
        .expect("every place is an object")
        .entry(key)
        .or_insert(empty)
}

fn placed(issues: &Value, start: &[Value]) -> Vec<(Vec<Value>, Value)> {
    let mut found = Vec::new();
    for issue in &*issues.each() {
        let path = [start, &*issue["path"].each()].concat();
        let options = issue.prop("errors").map(|errors| errors.each());
        match (issue["code"].as_str(), options) {
            (Some("invalid_union"), Some(options)) if !options.is_empty() => {
                found.extend(options.iter().flat_map(|issues| placed(issues, &path)));
            }
            (Some("invalid_key" | "invalid_element"), _) => {
                found.extend(placed(&issue["issues"], &path));
            }
            _ => found.push((path, issue["message"].clone())),
        }
    }
    found
}

fn dotted(path: &[Value]) -> String {
    let mut text = String::new();
    for key in path {
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || "_$".contains(letter);
        match key.as_str() {
            Some(key) if key.chars().all(is_name) => {
                if !text.is_empty() {
                    text.push('.');
                }
                text.push_str(key);
            }
            _ => text.push_str(&format!("[{key}]")),
        }
    }
    text
}
