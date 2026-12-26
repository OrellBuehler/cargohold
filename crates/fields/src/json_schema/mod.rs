mod formats;
mod prepare;

use std::{collections::HashMap, fmt};

use cargohold_contracts::{
    Document, Error, JsonSchema, PathSegment, Result, Value, js_number, js_number_to_string,
};
use http::StatusCode;

use self::{formats::check_text, prepare::Schemas, prepare::tuple};
use crate::js::{to_json_text, to_text};

const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

pub(crate) fn validate(schema: &JsonSchema, value: Option<&Value>) -> Result<Option<String>> {
    let is_empty = match value {
        None | Some(Value::Null) => true,
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(object)) => object.is_empty(),
        Some(_) => false,
    };
    if is_empty {
        return Ok(None);
    }
    let Some(root) = &schema.schema else {
        return Err(Error::internal(format!(
            "The JSON schema {} is not part of the config. Cargohold loads no schemas from other \
             websites.",
            schema.uri
        )));
    };
    match check_schema(root, value) {
        Ok(checked) if checked.issues.is_empty() => Ok(None),
        Ok(checked) => {
            let messages: Vec<_> = checked.issues.iter().map(ToString::to_string).collect();
            Ok(Some(messages.join(", ")))
        }
        Err(error) if error.status == StatusCode::NOT_IMPLEMENTED => Err(error),
        Err(error) => Ok(Some(error.message.clone())),
    }
}

pub fn check_schema(schema: &Value, input: Option<&Value>) -> Result<CheckedInput> {
    Ok(Schemas::new(schema)?.check(schema, input))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    Continue,
    SkipRules,
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    InvalidKey,
    InvalidUnion(Vec<Vec<SchemaIssue>>),
    Other,
    UnrecognizedKeys(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SchemaIssue {
    after: After,
    kind: Kind,
    pub message: String,
    pub path: Vec<PathSegment>,
}

impl fmt::Display for SchemaIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.path.is_empty() {
            let path: Vec<_> = self.path.iter().map(ToString::to_string).collect();
            write!(f, "{}: ", path.join("."))?;
        }
        f.write_str(&self.message)
    }
}

impl SchemaIssue {
    fn new(message: String) -> Self {
        Self {
            after: After::SkipRules,
            kind: Kind::Other,
            message,
            path: Vec::new(),
        }
    }

    fn rule(message: String) -> Self {
        Self {
            after: After::Continue,
            ..Self::new(message)
        }
    }

    fn wrong_type(expected: &str, input: Option<&Value>) -> Self {
        Self::new(format!(
            "Invalid input: expected {expected}, received {}",
            type_name(input)
        ))
    }

    fn invalid_union(branches: Vec<Vec<Self>>) -> Self {
        Self {
            kind: Kind::InvalidUnion(branches),
            ..Self::new("Invalid input".into())
        }
    }

    fn unrecognized(keys: Vec<String>) -> Self {
        let names: Vec<_> = keys.iter().map(|key| format!("\"{key}\"")).collect();
        let plural = if keys.len() > 1 { "s" } else { "" };
        Self {
            after: After::Continue,
            message: format!("Unrecognized key{plural}: {}", names.join(", ")),
            kind: Kind::UnrecognizedKeys(keys),
            path: Vec::new(),
        }
    }

    fn below(mut self, segment: PathSegment) -> Self {
        self.path.insert(0, segment);
        self
    }

    pub fn branches(&self) -> Option<&[Vec<Self>]> {
        match &self.kind {
            Kind::InvalidUnion(branches) => Some(branches),
            _ => None,
        }
    }

    fn rejected_keys(&self) -> Option<Vec<&str>> {
        match (&self.kind, self.path.as_slice()) {
            (Kind::UnrecognizedKeys(keys), []) => Some(keys.iter().map(String::as_str).collect()),
            (Kind::InvalidKey, [PathSegment::Key(key)]) => Some(vec![key]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckedInput {
    pub issues: Vec<SchemaIssue>,
    pub value: Option<Value>,
    is_stopped: bool,
}

impl CheckedInput {
    fn new(value: Option<Value>, issues: Vec<SchemaIssue>) -> Self {
        Self {
            issues,
            value,
            is_stopped: false,
        }
    }

    fn wrong_type(expected: &str, input: Option<&Value>) -> Self {
        Self::new(
            input.cloned(),
            vec![SchemaIssue::wrong_type(expected, input)],
        )
    }

    fn stopped(input: Option<Value>, issues: Vec<SchemaIssue>) -> Self {
        Self {
            is_stopped: true,
            ..Self::new(input, issues)
        }
    }

    pub fn is_aborted(&self) -> bool {
        self.is_stopped
            || self
                .issues
                .iter()
                .any(|issue| issue.after != After::Continue)
    }

    fn add(&mut self, segment: impl Into<PathSegment>, issues: Vec<SchemaIssue>) {
        let segment = segment.into();
        let issues = issues.into_iter();
        self.issues
            .extend(issues.map(|issue| issue.below(segment.clone())));
    }
}

fn type_name(input: Option<&Value>) -> &str {
    match input {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(object)) => match object.get("$number") {
            Some(Value::String(number)) => number,
            _ => "object",
        },
    }
}

fn limit(schema: &Document, name: &str) -> Option<f64> {
    schema.get(name)?.as_f64()
}

fn is_same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(_) | Value::Object(_), _) => false,
        (left, right) => left == right,
    }
}

fn check_size(schema: &Document, names: [&str; 2], checked: &mut CheckedInput) {
    let (origin, unit, length) = match &checked.value {
        Some(Value::String(text)) => ("string", "characters", text.chars().count()),
        Some(Value::Array(items)) => ("array", "items", items.len()),
        _ => return,
    };
    if checked
        .issues
        .iter()
        .any(|issue| issue.after == After::Stop)
    {
        return;
    }
    let length = length as f64;
    if let Some(min) = limit(schema, names[0]).filter(|min| length < *min) {
        checked.issues.push(SchemaIssue::rule(format!(
            "Too small: expected {origin} to have >={min} {unit}"
        )));
    }
    if let Some(max) = limit(schema, names[1]).filter(|max| length > *max) {
        checked.issues.push(SchemaIssue::rule(format!(
            "Too big: expected {origin} to have <={max} {unit}"
        )));
    }
}

fn check_number(schema: &Document, number: f64, is_integer: bool) -> Vec<SchemaIssue> {
    if is_integer && number.fract() != 0.0 {
        return vec![SchemaIssue {
            after: After::Stop,
            ..SchemaIssue::wrong_type("int", Some(&js_number(number)))
        }];
    }
    let mut issues = Vec::new();
    if is_integer && number.abs() > SAFE_INTEGER {
        issues.push(SchemaIssue::rule(if number > 0.0 {
            format!("Too big: expected int to be <={SAFE_INTEGER}")
        } else {
            format!("Too small: expected int to be >=-{SAFE_INTEGER}")
        }));
    }
    let bound = |name: &str, exclusive: &str| match schema.get(exclusive) {
        Some(Value::Bool(true)) => (None, limit(schema, name)),
        _ => (limit(schema, name), limit(schema, exclusive)),
    };
    let (min, above) = bound("minimum", "exclusiveMinimum");
    let (max, below) = bound("maximum", "exclusiveMaximum");
    for (limit, is_wrong, text) in [
        (
            min,
            number < min.unwrap_or(number),
            "small: expected number to be >=",
        ),
        (
            max,
            number > max.unwrap_or(number),
            "big: expected number to be <=",
        ),
        (
            above,
            above.is_some_and(|min| number <= min),
            "small: expected number to be >",
        ),
        (
            below,
            below.is_some_and(|max| number >= max),
            "big: expected number to be <",
        ),
    ] {
        if let Some(limit) = limit.filter(|_| is_wrong) {
            let limit = js_number_to_string(limit);
            issues.push(SchemaIssue::rule(format!("Too {text}{limit}")));
        }
    }
    if let Some(step) = limit(schema, "multipleOf") {
        let ratio = number / step;
        let tolerance = 4.0 * f64::EPSILON * ratio.abs().max(1.0);
        let is_multiple = (ratio - ratio.round()).abs() < tolerance;
        if !is_multiple {
            let step = js_number_to_string(step);
            issues.push(SchemaIssue::rule(format!(
                "Invalid number: must be a multiple of {step}"
            )));
        }
    }
    issues
}

impl Schemas<'_> {
    fn check(&self, schema: &Value, input: Option<&Value>) -> CheckedInput {
        let schema = match schema {
            Value::Bool(false) => return CheckedInput::wrong_type("never", input),
            Value::Object(schema) => schema,
            _ => return CheckedInput::new(input.cloned(), Vec::new()),
        };
        if input.is_none()
            && let Some(default) = schema.get("default")
        {
            return CheckedInput::new(Some(default.clone()), Vec::new());
        }
        let list = |name| schema.get(name).and_then(Value::as_array);
        let has_type = ["type", "enum", "const"]
            .iter()
            .any(|name| schema.contains_key(*name));
        let mut checked = has_type.then(|| self.check_own(schema, input));
        let mut add = |part| {
            checked = Some(match checked.take() {
                Some(checked) => intersect(checked, part, input),
                None => part,
            });
        };
        for (options, is_exclusive) in [(list("anyOf"), false), (list("oneOf"), true)] {
            if let Some(options) = options {
                let results = options.iter().map(|option| self.check(option, input));
                add(check_union(results.collect(), input, is_exclusive));
            }
        }
        for option in list("allOf").into_iter().flatten() {
            add(self.check(option, input));
        }
        checked.unwrap_or_else(|| self.check_own(schema, input))
    }

    fn check_own(&self, schema: &Document, input: Option<&Value>) -> CheckedInput {
        if schema.contains_key("not") {
            return CheckedInput::wrong_type("never", input);
        }
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            return match self.resolve(reference) {
                Ok(definition) => self.check(definition, input),
                Err(error) => {
                    let issue = SchemaIssue::new(error.message.clone());
                    CheckedInput::new(input.cloned(), vec![issue])
                }
            };
        }
        if let Some(values) = schema.get("enum").and_then(Value::as_array) {
            return check_values(values, input);
        }
        if let Some(value) = schema.get("const") {
            return check_values(std::slice::from_ref(value), input);
        }
        match schema.get("type") {
            Some(Value::String(name)) => self.check_type(schema, name, input),
            Some(Value::Array(names)) => {
                let names = names.iter().filter_map(Value::as_str);
                let results = names.map(|name| self.check_type(schema, name, input));
                check_union(results.collect(), input, false)
            }
            _ => CheckedInput::new(input.cloned(), Vec::new()),
        }
    }

    fn check_type(&self, schema: &Document, name: &str, input: Option<&Value>) -> CheckedInput {
        match (name, input) {
            ("object" | "record", Some(Value::Object(object)))
                if !object.contains_key("$number") =>
            {
                self.check_object(schema, object)
            }
            ("object", _) => {
                let records = object_patterns(schema).map(|_| "record");
                let has_object = records.clone().next().is_none()
                    || schema
                        .get("properties")
                        .and_then(Value::as_object)
                        .is_some_and(|properties| !properties.is_empty());
                let names = has_object.then_some("object").into_iter().chain(records);
                let issues = names.map(|name| SchemaIssue::wrong_type(name, input));
                CheckedInput::new(input.cloned(), issues.collect())
            }
            ("array", Some(Value::Array(items))) => self.check_array(schema, items),
            ("array", _) => {
                let name = tuple(schema).map_or("array", |_| "tuple");
                let mut checked = CheckedInput::wrong_type(name, input);
                check_size(schema, ["minItems", "maxItems"], &mut checked);
                checked
            }
            ("integer" | "number", Some(Value::Number(number))) => {
                let number = number.as_f64().unwrap_or(f64::NAN);
                let issues = check_number(schema, number, name == "integer");
                CheckedInput::new(input.cloned(), issues)
            }
            ("string", Some(Value::String(text))) => {
                let (text, issues) = check_text(self, schema, text);
                let mut checked = CheckedInput::new(Some(text.as_str().into()), issues);
                check_size(schema, ["minLength", "maxLength"], &mut checked);
                let pattern = schema.get("pattern").and_then(Value::as_str);
                checked.issues.extend(self.check_pattern(pattern, &text));
                checked
            }
            ("string", _) => {
                let mut checked = CheckedInput::wrong_type(name, input);
                check_size(schema, ["minLength", "maxLength"], &mut checked);
                checked
            }
            ("boolean", Some(Value::Bool(_))) | ("null", Some(Value::Null)) => {
                CheckedInput::new(input.cloned(), Vec::new())
            }
            ("integer", _) => CheckedInput::wrong_type("number", input),
            _ => CheckedInput::wrong_type(name, input),
        }
    }

    fn check_array(&self, schema: &Document, items: &[Value]) -> CheckedInput {
        let input = || Some(Value::from(items.to_vec()));
        let guards = self.guard_array(schema, items);
        if !guards.is_empty() {
            return CheckedInput::stopped(input(), guards);
        }
        let mut checked = match tuple(schema) {
            Some((positions, rest)) => self.check_tuple(schema, positions, rest, items),
            None => {
                let Some(schema_of_items) = schema.get("items") else {
                    return CheckedInput::new(input(), Vec::new());
                };
                let max = limit(schema, "maxItems").filter(|max| items.len() as f64 > *max);
                if let Some(max) = max {
                    let issue = SchemaIssue {
                        after: After::Stop,
                        ..SchemaIssue::new(format!("Too big: expected array to have <={max} items"))
                    };
                    return CheckedInput::new(input(), vec![issue]);
                }
                let mut checked = CheckedInput::new(None, Vec::new());
                let mut output = Vec::new();
                for (index, item) in items.iter().enumerate() {
                    let result = self.check(schema_of_items, Some(item));
                    checked.add(index, result.issues);
                    output.push(result.value.unwrap_or_default());
                }
                checked.value = Some(output.into());
                checked
            }
        };
        check_size(schema, ["minItems", "maxItems"], &mut checked);
        checked
    }

    fn check_tuple(
        &self,
        schema: &Document,
        positions: &[Value],
        rest: Option<&Value>,
        items: &[Value],
    ) -> CheckedInput {
        let required = limit(schema, "minItems").unwrap_or_default() as usize;
        let required = required.min(positions.len());
        let is_closed = rest == Some(&Value::Bool(false));
        let mut checked = CheckedInput::new(Some(Vec::<Value>::new().into()), Vec::new());
        if is_closed && items.len() < required {
            checked.issues.push(SchemaIssue::new(format!(
                "Too small: expected array to have >={required} items"
            )));
            return checked;
        }
        if is_closed && items.len() > positions.len() {
            checked.issues.push(SchemaIssue::new(format!(
                "Too big: expected array to have <={} items",
                positions.len()
            )));
        }
        let mut output = Vec::new();
        let count = positions.len().min(items.len().max(required));
        let others = items.len().saturating_sub(positions.len());
        let others = if is_closed { 0 } else { others };
        let rest = rest.unwrap_or(&Value::Bool(true));
        for index in (positions.len()..positions.len() + others).chain(0..count) {
            let result = self.check(positions.get(index).unwrap_or(rest), items.get(index));
            checked.add(index, result.issues);
            output.push((index, result.value.unwrap_or_default()));
        }
        output.sort_by_key(|(index, _)| *index);
        checked.value = Some(output.into_iter().map(|(_, value)| value).collect());
        checked
    }

    fn guard_array(&self, schema: &Document, items: &[Value]) -> Vec<SchemaIssue> {
        let mut issues = Vec::new();
        if schema.get("uniqueItems") == Some(&Value::Bool(true)) {
            let mut seen: HashMap<String, usize> = HashMap::new();
            for (index, item) in items.iter().enumerate() {
                let first = *seen.entry(sorted_text(item)).or_insert(index);
                if first != index {
                    let message = format!(
                        "Array items must be unique: element at index {index} duplicates the one at index {first}"
                    );
                    issues.push(SchemaIssue::rule(message).below(index.into()));
                }
            }
        }
        if let Some(contains) = schema.get("contains") {
            let matches = items
                .iter()
                .filter(|item| self.check(contains, Some(item)).issues.is_empty());
            let count = matches.count();
            let plural = |count: f64| if count == 1.0 { "element" } else { "elements" };
            let min = limit(schema, "minContains").unwrap_or(1.0);
            if (count as f64) < min {
                issues.push(SchemaIssue::rule(format!(
                    "Array must contain at least {min} matching {}; found {count}",
                    plural(min)
                )));
            }
            if let Some(max) = limit(schema, "maxContains").filter(|max| count as f64 > *max) {
                issues.push(SchemaIssue::rule(format!(
                    "Array must contain at most {max} matching {}",
                    plural(max)
                )));
            }
        }
        issues
    }

    fn guard_object(&self, schema: &Document, input: &Document) -> Vec<SchemaIssue> {
        let mut issues = Vec::new();
        let count = input.len() as f64;
        if let Some(min) = limit(schema, "minProperties").filter(|min| count < *min) {
            issues.push(SchemaIssue::rule(format!(
                "Too small: expected object to have >={min} properties"
            )));
        }
        if let Some(max) = limit(schema, "maxProperties").filter(|max| count > *max) {
            issues.push(SchemaIssue::rule(format!(
                "Too big: expected object to have <={max} properties"
            )));
        }
        let Some(names) = schema.get("propertyNames") else {
            return issues;
        };
        let mut names = names.clone();
        if let Value::Object(names) = &mut names {
            names.entry("type").or_insert_with(|| "string".into());
        }
        for key in input.keys() {
            let name = Value::from(key.as_str());
            if !self.check(&names, Some(&name)).issues.is_empty() {
                issues.push(SchemaIssue {
                    kind: Kind::InvalidKey,
                    path: vec![key.as_str().into()],
                    ..SchemaIssue::rule("Invalid key in record".into())
                });
            }
        }
        issues
    }

    fn check_object(&self, schema: &Document, input: &Document) -> CheckedInput {
        let guards = self.guard_object(schema, input);
        if !guards.is_empty() {
            return CheckedInput::stopped(Some(input.clone().into()), guards);
        }
        let empty = Document::new();
        let properties = schema.get("properties").and_then(Value::as_object);
        let properties = properties.unwrap_or(&empty);
        let required = schema.get("required").and_then(Value::as_array);
        let is_required = |name: &str| {
            required.is_some_and(|required| required.iter().any(|one| one.as_str() == Some(name)))
        };
        let mut checked = CheckedInput::new(None, Vec::new());
        let mut output = Document::new();
        for (name, property) in properties {
            let value = input.get(name);
            let mut result = self.check(property, value);
            if value.is_none() && !is_required(name) {
                output.extend(result.value.map(|value| (name.clone(), value)));
                continue;
            }
            if value.is_none() && result.value.is_none() && result.issues.is_empty() {
                let missing = SchemaIssue::wrong_type("nonoptional", None);
                result.issues.push(missing);
            }
            checked.add(name.as_str(), result.issues);
            output.extend(result.value.map(|value| (name.clone(), value)));
        }
        let patterns: Vec<_> = object_patterns(schema).collect();
        for (pattern, schema) in &patterns {
            for (name, value) in input {
                if self.matches(pattern, name) {
                    let result = self.check(schema, Some(value));
                    checked.add(name.as_str(), result.issues);
                    output.extend(result.value.map(|value| (name.clone(), value)));
                }
            }
        }
        let is_known = |name: &str| {
            properties.contains_key(name)
                || patterns
                    .iter()
                    .any(|(pattern, _)| self.matches(pattern, name))
        };
        let mut unknown = Vec::new();
        for (name, value) in input.iter().filter(|(name, _)| !is_known(name)) {
            match schema.get("additionalProperties") {
                Some(Value::Bool(false)) => unknown.push(name.clone()),
                Some(additional @ Value::Object(_)) if patterns.is_empty() => {
                    let result = self.check(additional, Some(value));
                    checked.add(name.as_str(), result.issues);
                    output.extend(result.value.map(|value| (name.clone(), value)));
                }
                _ => {
                    output.insert(name.clone(), value.clone());
                }
            }
        }
        if !unknown.is_empty() && (patterns.is_empty() || !checked.is_aborted()) {
            checked.issues.push(SchemaIssue::unrecognized(unknown));
        }
        checked.value = Some(output.into());
        checked
    }
}

fn object_patterns(schema: &Document) -> impl Iterator<Item = (&str, &Value)> + Clone {
    let patterns = schema.get("patternProperties").and_then(Value::as_object);
    let patterns = patterns.into_iter().flatten();
    patterns.map(|(pattern, schema)| (pattern.as_str(), schema))
}

fn sorted_text(value: &Value) -> String {
    match value {
        Value::Object(object) => {
            let mut entries: Vec<_> = object.iter().collect();
            entries.sort_unstable_by_key(|(key, _)| *key);
            let entries = entries.into_iter().map(|(key, value)| {
                format!(
                    "{}:{}",
                    to_json_text(&key.as_str().into()),
                    sorted_text(value)
                )
            });
            format!("{{{}}}", entries.collect::<Vec<_>>().join(","))
        }
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(sorted_text).collect();
            format!("[{}]", items.join(","))
        }
        value => to_json_text(value),
    }
}

fn check_values(values: &[Value], input: Option<&Value>) -> CheckedInput {
    if input.is_some_and(|input| values.iter().any(|value| is_same(value, input))) {
        return CheckedInput::new(input.cloned(), Vec::new());
    }
    let literal = |value: &Value| match value {
        Value::String(text) => format!("\"{text}\""),
        value => to_text(value),
    };
    let issue = match values {
        [] => SchemaIssue::wrong_type("never", input),
        [value] => SchemaIssue::new(format!("Invalid input: expected {}", literal(value))),
        values if values.iter().all(Value::is_string) => {
            let values: Vec<_> = values.iter().map(literal).collect();
            SchemaIssue::new(format!(
                "Invalid option: expected one of {}",
                values.join("|")
            ))
        }
        values => {
            let one = |value| check_values(std::slice::from_ref(value), input).issues;
            SchemaIssue::invalid_union(values.iter().map(one).collect())
        }
    };
    CheckedInput::new(input.cloned(), vec![issue])
}

fn check_union(
    mut results: Vec<CheckedInput>,
    input: Option<&Value>,
    is_exclusive: bool,
) -> CheckedInput {
    if results.len() == 1 {
        return results.swap_remove(0);
    }
    let mut matches = results
        .iter()
        .enumerate()
        .filter(|(_, result)| result.issues.is_empty())
        .map(|(index, _)| index);
    let (first, second) = (matches.next(), matches.next());
    if is_exclusive && second.is_some() {
        let issue = SchemaIssue {
            message: "Invalid input: more than one option matched".into(),
            ..SchemaIssue::invalid_union(Vec::new())
        };
        return CheckedInput::new(input.cloned(), vec![issue]);
    }
    if let Some(index) = first {
        return results.swap_remove(index);
    }
    if !is_exclusive {
        let mut usable = results
            .iter()
            .enumerate()
            .filter(|(_, result)| !result.is_aborted())
            .map(|(index, _)| index);
        if let (Some(index), None) = (usable.next(), usable.next()) {
            return results.swap_remove(index);
        }
    }
    let branches = results.into_iter().map(|result| result.issues).collect();
    CheckedInput::new(input.cloned(), vec![SchemaIssue::invalid_union(branches)])
}

fn merge(left: Value, right: Value) -> Value {
    match (left, right) {
        (Value::Object(mut left), Value::Object(right)) => {
            for (key, value) in right {
                let value = match left.get_mut(&key) {
                    Some(own) => merge(own.take(), value),
                    None => value,
                };
                left.insert(key, value);
            }
            left.into()
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            let items = left.into_iter().zip(right);
            items.map(|(left, right)| merge(left, right)).collect()
        }
        (_, right) => right,
    }
}

fn intersect(left: CheckedInput, right: CheckedInput, input: Option<&Value>) -> CheckedInput {
    let rejected = |issues: &[SchemaIssue]| -> Vec<String> {
        let keys = issues.iter().filter_map(SchemaIssue::rejected_keys);
        keys.flatten().map(str::to_owned).collect()
    };
    let (own, other) = (rejected(&left.issues), rejected(&right.issues));
    let both: Vec<_> = own.into_iter().filter(|key| other.contains(key)).collect();
    let all = || left.issues.iter().chain(&right.issues);
    let is_about_keys = |issue: &&SchemaIssue| issue.rejected_keys().is_some();
    let mut issues: Vec<_> = all()
        .filter(|issue| !is_about_keys(issue))
        .cloned()
        .collect();
    let first = all().find_map(|issue| match &issue.kind {
        Kind::UnrecognizedKeys(keys) if issue.path.is_empty() => Some(keys),
        _ => None,
    });
    let (listed, others): (Vec<_>, Vec<_>) = both
        .into_iter()
        .partition(|key| first.is_some_and(|keys| keys.contains(key)));
    if !listed.is_empty() {
        issues.push(SchemaIssue::unrecognized(listed));
    }
    for key in others {
        let path = [PathSegment::Key(key)];
        let own = all().find(|issue| issue.kind == Kind::InvalidKey && issue.path == path);
        issues.extend(own.cloned());
    }
    let value = match (left.value, right.value) {
        _ if !issues.is_empty() => input.cloned(),
        (Some(left), Some(right)) => Some(merge(left, right)),
        (left, right) => right.or(left),
    };
    CheckedInput::new(value, issues)
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    fn check(schema: &Value, value: &Value) -> Option<String> {
        let schema = JsonSchema {
            file_match: Vec::new(),
            schema: Some(schema.clone()),
            uri: "a://b/foo.json".into(),
        };
        validate(&schema, Some(value)).unwrap()
    }

    #[test]
    fn messages_match_payload() {
        let person = json!({
            "type": "object",
            "required": ["name"],
            "properties": {
                "name": { "type": "string", "minLength": 2 },
                "age": { "type": "integer", "minimum": 0 },
                "kind": { "enum": ["a", "b"] },
                "address": { "$ref": "#/$defs/address" },
            },
            "$defs": {
                "address": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": { "zip": { "type": "string" } },
                },
            },
        });
        let tuple = json!({
            "type": "array",
            "items": [{ "type": "number", "maximum": 180 }, { "type": "number" }],
            "additionalItems": false,
            "minItems": 2,
        });
        let either = json!({ "anyOf": [{ "type": "string", "maxLength": 2 }, { "type": "null" }] });
        let one = json!({ "oneOf": [{ "type": ["object", "null"] }, { "type": "null" }] });
        for (schema, value, expected) in [
            (
                &person,
                json!({ "name": "Al", "age": 3, "kind": "a", "other": 1 }),
                "",
            ),
            (
                &person,
                json!({ "age": "x" }),
                "name: Invalid input: expected string, received undefined, \
                age: Invalid input: expected number, received string",
            ),
            (
                &person,
                json!({ "name": "A", "age": 1.5, "kind": "c" }),
                "name: Too small: expected string to have >=2 characters, \
                age: Invalid input: expected int, received number, \
                kind: Invalid option: expected one of \"a\"|\"b\"",
            ),
            (
                &person,
                json!({ "name": "Al", "address": { "zip": 1, "x": 1, "y": 2 } }),
                "address.zip: Invalid input: expected string, received number, \
                address: Unrecognized keys: \"x\", \"y\"",
            ),
            (&tuple, json!([1, 2]), ""),
            (
                &tuple,
                json!([200, "a"]),
                "0: Too big: expected number to be <=180, \
                1: Invalid input: expected number, received string",
            ),
            (
                &tuple,
                json!({ "a": 1 }),
                "Invalid input: expected tuple, received object",
            ),
            (&either, json!("ab"), ""),
            (
                &either,
                json!("abc"),
                "Too big: expected string to have <=2 characters",
            ),
            (&either, json!(5), "Invalid input"),
            (&one, json!({ "a": 1 }), ""),
            (&one, json!(5), "Invalid input"),
            (
                &json!({ "not": { "type": "null" } }),
                json!(1),
                "not is not supported in Zod (except { not: {} } for never)",
            ),
            (&json!({ "enum": [10, 5] }), json!(10.0), ""),
            (&json!({ "enum": [10, 5] }), json!(1), "Invalid input"),
        ] {
            let message = check(schema, &value).unwrap_or_default();
            assert_eq!(message, expected, "{value}");
        }
        assert_eq!(check(&one, &Value::Null), None);
    }

    fn describe(issue: &SchemaIssue) -> Value {
        let mut described = json!({ "message": issue.message, "path": issue.path });
        if let Some(branches) = issue.branches() {
            let branches = branches.iter();
            let errors = branches.map(|branch| branch.iter().map(describe).collect());
            described["errors"] = Value::Array(errors.collect());
        }
        described
    }

    #[test]
    fn data_is_checked_like_in_payload() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../../tests/schemas.json")).unwrap();
        let mut wrong = Vec::new();
        for case in cases {
            for answer in case["answers"].as_array().unwrap() {
                let actual = match check_schema(&case["schema"], Some(&answer[0])) {
                    Ok(checked) if checked.issues.is_empty() => json!({ "data": checked.value }),
                    Ok(checked) => {
                        let issues: Vec<_> = checked.issues.iter().map(describe).collect();
                        json!({ "issues": issues })
                    }
                    Err(error) => json!({ "error": error.message }),
                };
                if actual != answer[1] {
                    wrong.push(format!(
                        "{} with {}\n  {} in Payload\n  {actual} here",
                        case["schema"], answer[0], answer[1]
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
