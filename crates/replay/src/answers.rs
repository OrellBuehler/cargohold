use cargohold_contracts::{
    Access, Body, Clause, Document, FieldHookOutput, Response, Result, Validity, Value, Where, json,
};
use http::HeaderMap;

use crate::arguments::Arguments;

pub enum Outcome {
    Same,
    Different(String),
    NotPorted(String),
}

pub trait Answer: Sized {
    fn actual(self, arguments: &Arguments<'_>) -> Value;
    fn expected(result: Option<&Value>, arguments: &Arguments<'_>) -> Value;

    fn compare(answer: Result<Self>, arguments: &Arguments<'_>) -> Outcome {
        let recording = arguments.recording;
        let answer = match answer {
            Err(error) if error.message.ends_with("is not implemented yet") => {
                return Outcome::NotPorted(error.message.clone());
            }
            answer => answer,
        };
        let (expected, actual) = match (&recording.error, answer) {
            (Some(failure), Ok(_)) if failure.name == "TypeError" => return Outcome::Same,
            (Some(failure), answer) => (
                json!({ "error": failure.message }),
                match answer {
                    Ok(answer) => answer.actual(arguments),
                    Err(error) => json!({ "error": &error.message }),
                },
            ),
            (None, answer) => (
                Self::expected(recording.result.as_ref(), arguments),
                match answer {
                    Ok(answer) => answer.actual(arguments),
                    Err(error) => json!({ "error": &error.message }),
                },
            ),
        };
        let expected_context = arguments
            .after("req")
            .or_else(|| arguments.get("req").cloned())
            .and_then(|req| req.get("context")?.as_object().cloned())
            .unwrap_or_default();
        let actual_context = arguments.req.context.to_document();
        let expected = json!({ "answer": expected, "context": own_keys(expected_context) });
        let actual = json!({ "answer": actual, "context": own_keys(actual_context) });
        match difference(&expected, &actual, arguments, &mut Vec::new()) {
            None => Outcome::Same,
            Some(difference) => {
                let args = json!(recording.args);
                Outcome::Different(format!("{difference}\n  args     {args}"))
            }
        }
    }
}

fn own_keys(mut context: Document) -> Document {
    context.retain(|key, _| !key.starts_with('_'));
    context
}

fn difference(
    expected: &Value,
    actual: &Value,
    arguments: &Arguments<'_>,
    path: &mut Vec<String>,
) -> Option<String> {
    let is_same = match (expected, actual) {
        (Value::Array(one), Value::Array(two)) if one.len() == two.len() => {
            return one
                .iter()
                .zip(two)
                .enumerate()
                .find_map(|(index, (one, two))| {
                    path.push(index.to_string());
                    let found = difference(one, two, arguments, path);
                    path.pop();
                    found
                });
        }
        (Value::Object(one), Value::Object(two)) => {
            return one.keys().chain(two.keys()).find_map(|key| {
                let part = |object: &Document| object.get(key).cloned().unwrap_or(Value::Null);
                path.push(key.clone());
                let found = difference(&part(one), &part(two), arguments, path);
                path.pop();
                found
            });
        }
        (Value::Object(one), Value::Null) => one.contains_key("$number"),
        (Value::Number(one), Value::Number(two)) => one.as_f64() == two.as_f64(),
        (Value::String(one), Value::String(two)) => {
            let is_time = |text: &str| text.len() == 24 && text.ends_with('Z');
            one == two
                || (is_time(one)
                    && is_time(two)
                    && *one >= arguments.recording.at
                    && *two >= arguments.started)
        }
        _ => expected == actual,
    };
    let path = path.join(".");
    (!is_same).then(|| format!("  at       {path}\n  expected {expected}\n  actual   {actual}"))
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn nothing_or<T: Into<Value>>(value: Option<T>) -> Value {
    json!({ "value": value.map(Into::into) })
}

impl Answer for bool {
    fn actual(self, _: &Arguments<'_>) -> Value {
        self.into()
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        result.is_some_and(is_truthy).into()
    }
}

impl Answer for () {
    fn actual(self, _: &Arguments<'_>) -> Value {
        Value::Null
    }

    fn expected(_: Option<&Value>, _: &Arguments<'_>) -> Value {
        Value::Null
    }
}

impl Answer for Access {
    fn actual(self, _: &Arguments<'_>) -> Value {
        match self {
            Self::Allow => true.into(),
            Self::Deny => false.into(),
            Self::Where(filter) => flat(filter),
        }
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        match result {
            Some(filter @ Value::Object(_)) => flat(filter.clone().into()),
            result => result.is_some_and(is_truthy).into(),
        }
    }
}

fn flat(filter: Where) -> Value {
    fn collect(filter: Where, clauses: &mut Vec<Value>) {
        for clause in filter.0 {
            match clause {
                Clause::And(filters) => filters
                    .into_iter()
                    .for_each(|filter| collect(filter, clauses)),
                Clause::Or(filters) => {
                    let filters: Vec<Value> = filters.into_iter().map(flat).collect();
                    clauses.push(json!({ "or": filters }));
                }
                Clause::Field(condition) => {
                    let operators = condition.operators.into_iter();
                    clauses.extend(operators.filter(|(_, value)| !value.is_null()).map(
                        |(operator, value)| {
                            json!({ "path": condition.path, "operator": operator.as_str(), "value": value })
                        },
                    ));
                }
                Clause::Invalid(path) => clauses.push(json!({ "invalid": path })),
            }
        }
    }
    let mut clauses = Vec::new();
    collect(filter, &mut clauses);
    clauses.into()
}

impl Answer for Option<Where> {
    fn actual(self, _: &Arguments<'_>) -> Value {
        nothing_or(self.map(flat))
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        nothing_or(
            result
                .filter(|filter| is_truthy(filter))
                .map(|filter| flat(filter.clone().into())),
        )
    }
}

impl Answer for Validity {
    fn actual(self, _: &Arguments<'_>) -> Value {
        match self {
            Self::Valid => true.into(),
            Self::Invalid(message) => message.into(),
        }
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        result.cloned().unwrap_or_default()
    }
}

impl Answer for String {
    fn actual(self, _: &Arguments<'_>) -> Value {
        self.into()
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        result.cloned().unwrap_or_default()
    }
}

impl Answer for Option<String> {
    fn actual(self, _: &Arguments<'_>) -> Value {
        nothing_or(self)
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        nothing_or(result.filter(|text| !text.is_null()).cloned())
    }
}

impl Answer for Option<Value> {
    fn actual(self, _: &Arguments<'_>) -> Value {
        nothing_or(self)
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        nothing_or(result.cloned())
    }
}

impl Answer for Option<Document> {
    fn actual(self, arguments: &Arguments<'_>) -> Value {
        match self {
            Some(document) => document.into(),
            None => arguments
                .get(subject(arguments))
                .cloned()
                .unwrap_or_default(),
        }
    }

    fn expected(result: Option<&Value>, arguments: &Arguments<'_>) -> Value {
        match result.filter(|result| is_truthy(result)) {
            Some(document) => document.clone(),
            None => {
                let key = subject(arguments);
                arguments
                    .after(key)
                    .or_else(|| arguments.get(key).cloned())
                    .unwrap_or_default()
            }
        }
    }
}

fn subject(arguments: &Arguments<'_>) -> &'static str {
    ["doc", "data", "user"]
        .into_iter()
        .find(|key| arguments.get(key).is_some())
        .unwrap_or("data")
}

impl Answer for FieldHookOutput {
    fn actual(self, arguments: &Arguments<'_>) -> Value {
        let mut sibling_data = arguments
            .get("siblingData")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let own = arguments.path();
        let place: Vec<String> = own.iter().map(ToString::to_string).collect();
        let place = place.join(".") + ".";
        let mut value = self.value.or_else(|| arguments.get("value").cloned());
        for (path, inner) in &self.data {
            if let (Some(own), Some(path)) = (&mut value, path.strip_prefix(&place)) {
                change(own, path, inner.clone());
            }
        }
        let changes = self.data.into_iter().filter_map(|(path, value)| {
            let parts: Vec<&str> = path.split('.').collect();
            let (name, parents) = parts.split_last()?;
            let is_sibling = parents.len() + 1 == own.len()
                && parents
                    .iter()
                    .zip(&own)
                    .all(|(one, two)| *one == two.to_string());
            is_sibling.then(|| (name.to_string(), value))
        });
        for (name, value) in self.sibling_data.into_iter().chain(changes) {
            match value {
                Some(value) => sibling_data.insert(name, value),
                None => sibling_data.shift_remove(&name),
            };
        }
        without_own(&mut sibling_data, arguments);
        json!({ "value": value, "siblingData": sibling_data })
    }

    fn expected(result: Option<&Value>, arguments: &Arguments<'_>) -> Value {
        let value = result.or_else(|| arguments.get("value"));
        let mut sibling_data = arguments
            .after("siblingData")
            .or_else(|| arguments.get("siblingData").cloned())
            .and_then(|data| data.as_object().cloned())
            .unwrap_or_default();
        without_own(&mut sibling_data, arguments);
        json!({ "value": value, "siblingData": sibling_data })
    }
}

fn change(value: &mut Value, path: &str, to: Option<Value>) {
    let (parents, name) = path.rsplit_once('.').unwrap_or(("", path));
    let pointer = match parents {
        "" => String::new(),
        parents => format!("/{}", parents.replace('.', "/")),
    };
    if let Some(Value::Object(object)) = value.pointer_mut(&pointer) {
        match to {
            Some(to) => object.insert(name.into(), to),
            None => object.shift_remove(name),
        };
    }
}

fn without_own(sibling_data: &mut Document, arguments: &Arguments<'_>) {
    let field = arguments.get("field").and_then(|field| field.get("name"));
    if let Some(name) = field.and_then(Value::as_str) {
        sibling_data.shift_remove(name);
    }
}

impl Answer for HeaderMap {
    fn actual(self, _: &Arguments<'_>) -> Value {
        self.iter()
            .map(|(name, value)| {
                let value = value.to_str().unwrap_or_default();
                (name.to_string(), Value::from(value))
            })
            .collect::<Document>()
            .into()
    }

    fn expected(result: Option<&Value>, arguments: &Arguments<'_>) -> Value {
        result
            .cloned()
            .or_else(|| arguments.after("headers"))
            .or_else(|| arguments.get("headers").cloned())
            .unwrap_or_default()
    }
}

impl Answer for Response {
    fn actual(self, _: &Arguments<'_>) -> Value {
        let (parts, body) = self.into_parts();
        let body = match &body {
            Body::Empty => "".into(),
            Body::Bytes(bytes) => String::from_utf8_lossy(bytes),
            Body::Stream(_) => "a stream".into(),
        };
        json!({ "status": parts.status.as_u16(), "body": parsed(&body) })
    }

    fn expected(result: Option<&Value>, _: &Arguments<'_>) -> Value {
        let response = result.and_then(|result| result.get("$response"));
        let part = |name: &str| response.and_then(|response| response.get(name));
        let body = part("body").and_then(Value::as_str).unwrap_or_default();
        json!({ "status": part("status"), "body": parsed(body) })
    }
}

fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|_| body.into())
}
