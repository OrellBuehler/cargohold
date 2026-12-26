use std::sync::Arc;

use cargohold_contracts::{Document, Value, json};

use super::errors::listed;
use crate::{Js, View};

type Choose = Arc<dyn Fn(&Value) -> Option<String> + Send + Sync>;

#[derive(Clone)]
pub enum Message {
    Chosen(Choose),
    Text(String),
}

pub struct Outcome {
    pub value: Option<Value>,
    pub issues: Vec<Issue>,
    pub is_stopped: bool,
}

pub struct Issue {
    parts: Document,
    path: Vec<Value>,
    message: String,
    pub goes_on: Option<bool>,
}

impl Outcome {
    pub fn new(value: Option<Value>) -> Self {
        Self {
            value,
            issues: Vec::new(),
            is_stopped: false,
        }
    }

    pub fn is_aborted_since(&self, start: usize) -> bool {
        self.is_stopped
            || self.issues[start..]
                .iter()
                .any(|issue| issue.goes_on != Some(true))
    }

    pub fn is_aborted_for_good(&self) -> bool {
        self.is_stopped || self.issues.iter().any(|issue| issue.goes_on == Some(false))
    }

    pub fn add_inside(&mut self, key: impl Into<Value>, issues: Vec<Issue>) {
        let key = key.into();
        self.issues.extend(issues.into_iter().map(|mut issue| {
            issue.path.insert(0, key.clone());
            issue
        }));
    }
}

impl Issue {
    pub fn new(parts: Value) -> Self {
        let Value::Object(parts) = parts else {
            unreachable!("issues are objects")
        };
        Self {
            parts,
            path: Vec::new(),
            message: String::new(),
            goes_on: None,
        }
    }

    pub fn given(issue: Value, goes_on: Option<bool>) -> Self {
        let Value::Object(mut parts) = issue else {
            let mut issue = Self::new(json!({ "message": issue, "code": "custom" }));
            issue.message = issue.parts["message"].to_text();
            return issue;
        };
        let own = parts.shift_remove("continue");
        let goes_on = match parts.get("fatal").is_truthy() {
            true => Some(false),
            false => own.and_then(|own| own.as_bool()).or(goes_on),
        };
        if parts.get("code").is_nullish() {
            parts.insert("code".into(), "custom".into());
        }
        parts.shift_remove("input");
        Self {
            path: parts.get("path").each().into_owned(),
            message: parts.get("message").truthy_or("").to_text(),
            parts,
            goes_on,
        }
    }

    pub fn wrong_type(expected: &str) -> Self {
        Self::new(json!({ "expected": expected, "code": "invalid_type" }))
    }

    pub fn at(mut self, path: Vec<Value>) -> Self {
        self.parts.insert("path".into(), Value::Null);
        self.path = path;
        self
    }

    pub fn going_on(mut self, goes_on: bool) -> Self {
        self.goes_on = Some(goes_on);
        self
    }

    pub fn is(&self, code: &str) -> bool {
        self.parts["code"] == code
    }

    pub fn is_at_top(&self) -> bool {
        self.path.is_empty()
    }

    pub fn part(&self, key: &str) -> &Value {
        &self.parts[key]
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.parts.insert(key.into(), value.into());
    }

    pub fn with_message<'m>(
        mut self,
        own: impl Iterator<Item = &'m Message>,
        input: Option<&Value>,
    ) -> Self {
        if !self.message.is_empty() {
            return self;
        }
        let given = || {
            let mut issue = self.parts.clone();
            if let Some(input) = input {
                issue.insert("input".into(), input.clone());
            }
            Value::Object(issue)
        };
        let mut messages = own.filter_map(|message| match message {
            Message::Chosen(choose) => choose(&given()),
            Message::Text(text) => Some(text.clone()),
        });
        self.message = match messages.next() {
            Some(message) => message,
            None => self.known_message(input),
        };
        self
    }

    pub fn finished(self) -> Value {
        let mut parts = self.parts;
        parts.insert("path".into(), self.path.into());
        parts.insert("message".into(), self.message.into());
        parts.into()
    }

    fn known_message(&self, input: Option<&Value>) -> String {
        let part = |key: &str| self.parts.get(key).to_text();
        let size = |limit: &str, adjective: &str| {
            let adjective = match self.parts.get("exact").is_truthy() {
                true => "exactly ",
                false if self.parts.get("inclusive").is_truthy() => adjective,
                false => &adjective[..1],
            };
            let origin = self.parts.get("origin").defined_or("value").to_text();
            let limit = part(limit);
            let unit = match origin.as_str() {
                "array" | "set" => "items",
                "file" => "bytes",
                "map" => "entries",
                "string" => "characters",
                _ => return format!("{origin} to be {adjective}{limit}"),
            };
            format!("{origin} to have {adjective}{limit} {unit}")
        };
        match self.parts["code"].as_str().unwrap_or_default() {
            "invalid_type" => {
                let received = match self.parts.get("received") {
                    Some(received) if received == "Invalid Date" => "Date".into(),
                    Some(received) => received.to_text(),
                    None => name_of_type(input).into(),
                };
                format!(
                    "Invalid input: expected {}, received {received}",
                    part("expected")
                )
            }
            "invalid_value" => match self.parts.get("values").list().map(Vec::as_slice) {
                Some([value]) => format!("Invalid input: expected {}", listed([value], "|")),
                values => format!(
                    "Invalid option: expected one of {}",
                    listed(values.unwrap_or_default(), "|")
                ),
            },
            "too_big" => format!("Too big: expected {}", size("maximum", "<=")),
            "too_small" => format!("Too small: expected {}", size("minimum", ">=")),
            "invalid_format" => match part("format").as_str() {
                "starts_with" => {
                    format!("Invalid string: must start with \"{}\"", part("prefix"))
                }
                "ends_with" => format!("Invalid string: must end with \"{}\"", part("suffix")),
                "includes" => format!("Invalid string: must include \"{}\"", part("includes")),
                "regex" => format!("Invalid string: must match pattern {}", part("pattern")),
                format => format!("Invalid {}", super::formats::label(format)),
            },
            "not_multiple_of" => {
                format!("Invalid number: must be a multiple of {}", part("divisor"))
            }
            "unrecognized_keys" => {
                let keys = self.parts.get("keys");
                let keys = keys.each();
                let ending = if keys.len() > 1 { "s" } else { "" };
                format!("Unrecognized key{ending}: {}", listed(&*keys, ", "))
            }
            "invalid_key" => format!("Invalid key in {}", part("origin")),
            "invalid_union" => match self.parts.get("options").list() {
                Some(options) if !options.is_empty() => {
                    let options = options.iter().map(|own| format!("'{}'", own.to_text()));
                    let options: Vec<String> = options.collect();
                    format!(
                        "Invalid discriminator value. Expected {}",
                        options.join(" | ")
                    )
                }
                _ => "Invalid input".into(),
            },
            _ => "Invalid input".into(),
        }
    }
}

fn name_of_type(value: Option<&Value>) -> &'static str {
    match value.view() {
        View::Null => "null",
        View::Array(_) => "array",
        _ => value.type_of(),
    }
}
