use std::collections::HashMap;

use cargohold_contracts::{Document, Error, JsonSchema, Result, Value};

use crate::js::{text_length, to_json_text, to_text};

const UNSUPPORTED: [(&str, &str); 8] = [
    ("unevaluatedItems", "unevaluatedItems is not supported"),
    (
        "unevaluatedProperties",
        "unevaluatedProperties is not supported",
    ),
    ("if", "Conditional schemas (if/then/else) are not supported"),
    (
        "then",
        "Conditional schemas (if/then/else) are not supported",
    ),
    (
        "else",
        "Conditional schemas (if/then/else) are not supported",
    ),
    (
        "dependentSchemas",
        "dependentSchemas and dependentRequired are not supported",
    ),
    (
        "dependentRequired",
        "dependentSchemas and dependentRequired are not supported",
    ),
    (
        "not",
        "not is not supported in Zod (except { not: {} } for never)",
    ),
];
const MAX_DEPTH: usize = 200;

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
        return Err(Error::not_implemented(
            "a JSON schema that is loaded from its address",
        ));
    };
    let checker = Checker { root };
    match checker.check(root, value, 0) {
        Ok(issues) if issues.is_empty() => Ok(None),
        Ok(issues) => {
            let messages: Vec<_> = issues.into_iter().map(Issue::into_message).collect();
            Ok(Some(messages.join(", ")))
        }
        Err(Failure::Schema(message)) => Ok(Some(message)),
        Err(Failure::Missing(what)) => Err(Error::not_implemented(&what)),
    }
}

enum Failure {
    Schema(String),
    Missing(String),
}

#[derive(Clone, Debug, Default)]
struct Issue {
    path: Vec<String>,
    message: String,
    unknown_keys: Vec<String>,
    is_soft: bool,
}

impl Issue {
    fn hard(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }

    fn soft(message: impl Into<String>) -> Self {
        Self {
            is_soft: true,
            ..Self::hard(message)
        }
    }

    fn unknown_keys(keys: Vec<String>) -> Self {
        Self {
            unknown_keys: keys,
            ..Self::soft("")
        }
    }

    fn below(mut self, segment: impl ToString) -> Self {
        self.path.insert(0, segment.to_string());
        self
    }

    fn into_message(self) -> String {
        let message = if self.unknown_keys.is_empty() {
            self.message
        } else {
            let plural = if self.unknown_keys.len() > 1 { "s" } else { "" };
            let keys: Vec<_> = self
                .unknown_keys
                .iter()
                .map(|key| format!("\"{key}\""))
                .collect();
            format!("Unrecognized key{plural}: {}", keys.join(", "))
        };
        if self.path.is_empty() {
            message
        } else {
            format!("{}: {message}", self.path.join("."))
        }
    }
}

type Issues = Result<Vec<Issue>, Failure>;

fn type_name(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn wrong_type(expected: &str, value: Option<&Value>) -> Vec<Issue> {
    let received = type_name(value);
    vec![Issue::hard(format!(
        "Invalid input: expected {expected}, received {received}"
    ))]
}

fn primitive(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        value => to_text(value),
    }
}

fn number(schema: &Document, key: &str) -> Option<f64> {
    schema.get(key)?.as_f64()
}

fn is_same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| is_same(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, left)| right.get(key).is_some_and(|right| is_same(left, right)))
        }
        (left, right) => left == right,
    }
}

fn limits(schema: &Document, keys: [&str; 2], length: i64, origin: &str, unit: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    if let Some(min) = number(schema, keys[0]).filter(|min| (length as f64) < *min) {
        issues.push(Issue::soft(format!(
            "Too small: expected {origin} to have >={min} {unit}"
        )));
    }
    if let Some(max) = number(schema, keys[1]).filter(|max| length as f64 > *max) {
        issues.push(Issue::soft(format!(
            "Too big: expected {origin} to have <={max} {unit}"
        )));
    }
    issues
}

struct Checker<'a> {
    root: &'a Value,
}

impl Checker<'_> {
    fn resolve(&self, reference: &str) -> Result<&Value, Failure> {
        let Some(path) = reference.strip_prefix('#') else {
            return Err(Failure::Schema(
                "External $ref is not supported, only local refs (#/...) are allowed".into(),
            ));
        };
        let mut segments = path.split('/').filter(|segment| !segment.is_empty());
        let Some(group) = segments.next() else {
            return Ok(self.root);
        };
        let definitions = self.root.get("$defs").or(self.root.get("definitions"));
        segments
            .next()
            .filter(|_| group == "$defs" || group == "definitions")
            .map(|name| name.replace("~1", "/").replace("~0", "~"))
            .and_then(|name| definitions?.get(&name))
            .ok_or_else(|| Failure::Schema(format!("Reference not found: {reference}")))
    }

    fn check(&self, schema: &Value, value: Option<&Value>, depth: usize) -> Issues {
        if depth > MAX_DEPTH {
            return Err(Failure::Schema("The JSON schema is nested too deep".into()));
        }
        let depth = depth + 1;
        let schema = match schema {
            Value::Bool(false) => return Ok(wrong_type("never", value)),
            Value::Object(schema) => schema,
            _ => return Ok(Vec::new()),
        };
        let has_type = ["type", "enum", "const"]
            .iter()
            .any(|key| schema.contains_key(*key));
        let mut parts = Vec::new();
        let base = self.base(schema, value, depth)?;
        let choices = |key| schema.get(key).and_then(Value::as_array);
        for (key, is_exclusive) in [("anyOf", false), ("oneOf", true)] {
            if let Some(options) = choices(key) {
                parts.push(self.union(options, value, is_exclusive, depth)?);
            }
        }
        if let Some(all) = choices("allOf") {
            for schema in all {
                parts.push(self.check(schema, value, depth)?);
            }
        }
        if has_type || parts.is_empty() {
            parts.insert(0, base);
        }
        let mut parts = parts.into_iter();
        let first = parts.next().unwrap_or_default();
        Ok(parts.fold(first, intersect))
    }

    fn union(
        &self,
        options: &[Value],
        value: Option<&Value>,
        is_exclusive: bool,
        depth: usize,
    ) -> Issues {
        let mut results = Vec::new();
        for option in options {
            results.push(self.check(option, value, depth)?);
        }
        if results.len() == 1 {
            return Ok(results.remove(0));
        }
        match results.iter().filter(|issues| issues.is_empty()).count() {
            0 => {}
            1 => return Ok(Vec::new()),
            _ if is_exclusive => {
                return Ok(vec![Issue::hard(
                    "Invalid input: more than one option matched",
                )]);
            }
            _ => return Ok(Vec::new()),
        }
        if !is_exclusive {
            let is_soft = |issues: &Vec<Issue>| issues.iter().all(|issue| issue.is_soft);
            let mut soft = results.into_iter().filter(is_soft);
            if let (Some(issues), None) = (soft.next(), soft.next()) {
                return Ok(issues);
            }
        }
        Ok(vec![Issue::hard("Invalid input")])
    }

    fn base(&self, schema: &Document, value: Option<&Value>, depth: usize) -> Issues {
        if schema
            .get("not")
            .and_then(Value::as_object)
            .is_some_and(Document::is_empty)
        {
            return Ok(wrong_type("never", value));
        }
        for (key, message) in UNSUPPORTED {
            if schema.contains_key(key) {
                return Err(Failure::Schema(message.into()));
            }
        }
        for key in ["pattern", "patternProperties"] {
            if schema.contains_key(key) {
                return Err(Failure::Missing(format!("{key} in a JSON schema")));
            }
        }
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            return self.check(self.resolve(reference)?, value, depth);
        }
        if let Some(options) = schema.get("enum").and_then(Value::as_array) {
            return Ok(literals(options, value));
        }
        if let Some(constant) = schema.get("const") {
            return Ok(literals(std::slice::from_ref(constant), value));
        }
        match schema.get("type") {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::String(kind)) => self.typed(schema, kind, value, depth),
            Some(Value::Array(kinds)) => {
                let options: Vec<_> = kinds
                    .iter()
                    .map(|kind| {
                        let mut schema = schema.clone();
                        for key in ["anyOf", "oneOf", "allOf"] {
                            schema.shift_remove(key);
                        }
                        schema.insert("type".into(), kind.clone());
                        Value::Object(schema)
                    })
                    .collect();
                self.union(&options, value, false, depth)
            }
            Some(kind) => Err(Failure::Schema(format!(
                "Unsupported type: {}",
                to_json_text(kind)
            ))),
        }
    }

    fn typed(&self, schema: &Document, kind: &str, value: Option<&Value>, depth: usize) -> Issues {
        match (kind, value) {
            ("string", Some(Value::String(text))) => string(schema, text),
            ("number" | "integer", Some(Value::Number(number))) => {
                let number = number.as_f64().unwrap_or(f64::NAN);
                Ok(numeric(schema, number, kind == "integer"))
            }
            ("boolean", Some(Value::Bool(_))) | ("null", Some(Value::Null)) => Ok(Vec::new()),
            ("object", Some(Value::Object(object))) => self.object(schema, object, depth),
            ("array", Some(Value::Array(items))) => self.array(schema, items, depth),
            ("integer", _) => Ok(wrong_type("number", value)),
            ("array", _) if tuple(schema).is_some() => Ok(wrong_type("tuple", value)),
            ("string" | "number" | "boolean" | "null" | "object" | "array", _) => {
                Ok(wrong_type(kind, value))
            }
            _ => Err(Failure::Schema(format!("Unsupported type: {kind}"))),
        }
    }

    fn object(&self, schema: &Document, object: &Document, depth: usize) -> Issues {
        let mut guards = Vec::new();
        let count = object.len() as f64;
        if let Some(min) = number(schema, "minProperties").filter(|min| count < *min) {
            guards.push(Issue::soft(format!(
                "Too small: expected object to have >={min} properties"
            )));
        }
        if let Some(max) = number(schema, "maxProperties").filter(|max| count > *max) {
            guards.push(Issue::soft(format!(
                "Too big: expected object to have <={max} properties"
            )));
        }
        if let Some(names) = schema.get("propertyNames") {
            let mut names = names.clone();
            if let Value::Object(names) = &mut names {
                names.entry("type").or_insert_with(|| "string".into());
            }
            for key in object.keys() {
                let name = Value::from(key.as_str());
                if !self.check(&names, Some(&name), depth)?.is_empty() {
                    guards.push(Issue::soft("Invalid key in record").below(key));
                }
            }
        }
        if !guards.is_empty() {
            return Ok(guards);
        }

        let mut issues = Vec::new();
        let properties = schema.get("properties").and_then(Value::as_object);
        let required = schema.get("required").and_then(Value::as_array);
        for (key, property) in properties.into_iter().flatten() {
            let is_required = required
                .is_some_and(|required| required.iter().any(|name| name.as_str() == Some(key)));
            let value = object.get(key);
            if value.is_none() && (!is_required || property.get("default").is_some()) {
                continue;
            }
            let mut found = self.check(property, value, depth)?;
            if value.is_none() && found.is_empty() {
                found = wrong_type("nonoptional", value);
            }
            issues.extend(found.into_iter().map(|issue| issue.below(key)));
        }
        let others = object
            .iter()
            .filter(|(key, _)| !properties.is_some_and(|known| known.contains_key(*key)));
        match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => {
                let keys: Vec<_> = others.map(|(key, _)| key.clone()).collect();
                if !keys.is_empty() {
                    issues.push(Issue::unknown_keys(keys));
                }
            }
            Some(additional @ Value::Object(_)) => {
                for (key, value) in others {
                    let found = self.check(additional, Some(value), depth)?;
                    issues.extend(found.into_iter().map(|issue| issue.below(key)));
                }
            }
            _ => {}
        }
        Ok(issues)
    }

    fn array(&self, schema: &Document, items: &[Value], depth: usize) -> Issues {
        let guards = self.array_guards(schema, items, depth)?;
        if !guards.is_empty() {
            return Ok(guards);
        }
        let mut issues = Vec::new();
        let positions = tuple(schema);
        let (positions, rest) = match positions {
            Some((positions, rest)) => (positions, rest),
            None => (&[][..], schema.get("items")),
        };
        if rest == Some(&Value::Bool(false)) && items.len() > positions.len() {
            issues.push(Issue::hard(format!(
                "Too big: expected array to have <={} items",
                positions.len()
            )));
        }
        for (index, item) in items.iter().enumerate() {
            let schema = match (positions.get(index), rest) {
                (Some(schema), _) => schema,
                (None, Some(Value::Bool(false))) if tuple(schema).is_some() => continue,
                (None, Some(schema)) => schema,
                (None, None) => continue,
            };
            let found = self.check(schema, Some(item), depth)?;
            issues.extend(found.into_iter().map(|issue| issue.below(index)));
        }
        if schema.contains_key("items") || schema.contains_key("prefixItems") {
            let length = items.len() as i64;
            issues.extend(limits(
                schema,
                ["minItems", "maxItems"],
                length,
                "array",
                "items",
            ));
        }
        Ok(issues)
    }

    fn array_guards(&self, schema: &Document, items: &[Value], depth: usize) -> Issues {
        let mut issues = Vec::new();
        if schema.get("uniqueItems") == Some(&Value::Bool(true)) {
            let mut seen: HashMap<String, Vec<usize>> = HashMap::new();
            for (index, item) in items.iter().enumerate() {
                let same = seen.entry(sorted_text(item)).or_default();
                match same.iter().find(|first| is_same(&items[**first], item)) {
                    Some(first) => issues.push(
                        Issue::soft(format!(
                            "Array items must be unique: element at index {index} duplicates the one at index {first}"
                        ))
                        .below(index),
                    ),
                    None => same.push(index),
                }
            }
        }
        if let Some(contains) = schema.get("contains") {
            let mut count = 0.0;
            for item in items {
                if self.check(contains, Some(item), depth)?.is_empty() {
                    count += 1.0;
                }
            }
            let plural = |count: f64| if count == 1.0 { "element" } else { "elements" };
            let min = number(schema, "minContains").unwrap_or(1.0);
            if count < min {
                issues.push(Issue::soft(format!(
                    "Array must contain at least {min} matching {}; found {count}",
                    plural(min)
                )));
            }
            if let Some(max) = number(schema, "maxContains").filter(|max| count > *max) {
                issues.push(Issue::soft(format!(
                    "Array must contain at most {max} matching {}",
                    plural(max)
                )));
            }
        }
        Ok(issues)
    }
}

fn sorted_text(value: &Value) -> String {
    match value {
        Value::Object(object) => {
            let mut keys: Vec<_> = object.keys().map(String::as_str).collect();
            keys.sort_unstable();
            keys.join(",")
        }
        Value::Array(items) => format!("[{}]", items.len()),
        value => to_json_text(value),
    }
}

fn tuple(schema: &Document) -> Option<(&[Value], Option<&Value>)> {
    if let Some(Value::Array(positions)) = schema.get("prefixItems") {
        return Some((positions, schema.get("items")));
    }
    match schema.get("items") {
        Some(Value::Array(positions)) => Some((positions, schema.get("additionalItems"))),
        _ => None,
    }
}

fn intersect(mut left: Vec<Issue>, mut right: Vec<Issue>) -> Vec<Issue> {
    let take = |issues: &mut Vec<Issue>| {
        let position = issues
            .iter()
            .position(|issue| !issue.unknown_keys.is_empty() && issue.path.is_empty())?;
        Some(issues.remove(position).unknown_keys)
    };
    let unknown = (take(&mut left), take(&mut right));
    left.append(&mut right);
    if let (Some(first), Some(second)) = unknown {
        let both: Vec<_> = first
            .into_iter()
            .filter(|key| second.contains(key))
            .collect();
        if !both.is_empty() {
            left.push(Issue::unknown_keys(both));
        }
    }
    left
}

fn literals(options: &[Value], value: Option<&Value>) -> Vec<Issue> {
    if options.is_empty() {
        return wrong_type("never", value);
    }
    if value.is_some_and(|value| options.iter().any(|option| is_same(option, value))) {
        return Vec::new();
    }
    let is_mixed = !options.iter().all(Value::is_string);
    vec![Issue::hard(match options {
        [option] => format!("Invalid input: expected {}", primitive(option)),
        _ if is_mixed => "Invalid input".into(),
        _ => {
            let options: Vec<_> = options.iter().map(primitive).collect();
            format!("Invalid option: expected one of {}", options.join("|"))
        }
    })]
}

fn string(schema: &Document, text: &str) -> Issues {
    if let Some(format) = schema.get("format").and_then(Value::as_str) {
        return Err(Failure::Missing(format!(
            "the format {format} in a JSON schema"
        )));
    }
    let keys = ["minLength", "maxLength"];
    Ok(limits(
        schema,
        keys,
        text_length(text),
        "string",
        "characters",
    ))
}

fn numeric(schema: &Document, value: f64, is_integer: bool) -> Vec<Issue> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if is_integer && value.fract() != 0.0 {
        return vec![Issue::hard("Invalid input: expected int, received number")];
    }
    let mut issues = Vec::new();
    if is_integer && value.abs() > MAX_SAFE_INTEGER {
        issues.push(Issue::soft(if value > 0.0 {
            "Too big: expected int to be <=9007199254740991"
        } else {
            "Too small: expected int to be >=-9007199254740991"
        }));
    }
    let is_exclusive = |key: &str| schema.get(key) == Some(&Value::Bool(true));
    let bound = |key: &str, exclusive: &str| {
        let bound = number(schema, key);
        if is_exclusive(exclusive) {
            (None, bound)
        } else {
            (bound, number(schema, exclusive))
        }
    };
    let (min, above) = bound("minimum", "exclusiveMinimum");
    let (max, below) = bound("maximum", "exclusiveMaximum");
    for (is_wrong, size, sign, limit) in [
        (min.is_some_and(|min| value < min), "small", ">=", min),
        (max.is_some_and(|max| value > max), "big", "<=", max),
        (above.is_some_and(|min| value <= min), "small", ">", above),
        (below.is_some_and(|max| value >= max), "big", "<", below),
    ] {
        if let Some(limit) = limit.filter(|_| is_wrong) {
            let limit = cargohold_contracts::js_number_to_string(limit);
            issues.push(Issue::soft(format!(
                "Too {size}: expected number to be {sign}{limit}"
            )));
        }
    }
    if let Some(divisor) = number(schema, "multipleOf") {
        let ratio = value / divisor;
        if (ratio - ratio.round()).abs() > f64::EPSILON * ratio.abs().max(1.0) {
            issues.push(Issue::soft(format!(
                "Invalid number: must be a multiple of {divisor}"
            )));
        }
    }
    issues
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
                UNSUPPORTED[7].1,
            ),
            (&json!({ "enum": [10, 5] }), json!(10.0), ""),
            (&json!({ "enum": [10, 5] }), json!(1), "Invalid input"),
        ] {
            let message = check(schema, &value).unwrap_or_default();
            assert_eq!(message, expected, "{value}");
        }
        assert_eq!(check(&one, &Value::Null), None);
    }
}
