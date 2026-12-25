use std::collections::{HashMap, HashSet};

use cargohold_contracts::{Document, Error, Result, Value};
use regress::Regex;

use super::{
    SchemaIssue,
    formats::{self, pattern_of},
    object_patterns,
};
use crate::js::to_text;

const CONDITIONS: &str = "Conditional schemas (if/then/else) are not supported";
const DEPENDENTS: &str = "dependentSchemas and dependentRequired are not supported";
const UNSUPPORTED: [(&str, &str); 7] = [
    ("unevaluatedItems", "unevaluatedItems is not supported"),
    (
        "unevaluatedProperties",
        "unevaluatedProperties is not supported",
    ),
    ("if", CONDITIONS),
    ("then", CONDITIONS),
    ("else", CONDITIONS),
    ("dependentSchemas", DEPENDENTS),
    ("dependentRequired", DEPENDENTS),
];
const NOT_NEVER: &str = "not is not supported in Zod (except { not: {} } for never)";
const DRAFTS: [&str; 2] = [
    "http://json-schema.org/draft-04/schema#",
    "http://json-schema.org/draft-07/schema#",
];

pub(super) struct Schemas<'a> {
    definitions: Option<&'a Document>,
    group: &'static str,
    patterns: HashMap<String, Regex>,
    prepared: HashSet<&'a str>,
    root: &'a Value,
}

pub(super) fn tuple(schema: &Document) -> Option<(&[Value], Option<&Value>)> {
    if let Some(Value::Array(positions)) = schema.get("prefixItems") {
        return Some((positions, schema.get("items")));
    }
    match schema.get("items") {
        Some(Value::Array(positions)) => Some((positions, schema.get("additionalItems"))),
        _ => None,
    }
}

impl<'a> Schemas<'a> {
    pub fn new(root: &'a Value) -> Result<Self> {
        let is_draft = root["$schema"]
            .as_str()
            .is_some_and(|name| DRAFTS.contains(&name));
        let definitions = root.get("$defs").or(root.get("definitions"));
        let mut schemas = Self {
            definitions: definitions.and_then(Value::as_object),
            group: if is_draft { "definitions" } else { "$defs" },
            patterns: HashMap::new(),
            prepared: HashSet::new(),
            root,
        };
        schemas.prepare(root)?;
        Ok(schemas)
    }

    pub fn resolve(&self, reference: &str) -> Result<&'a Value> {
        let Some(path) = reference.strip_prefix('#') else {
            return Err(Error::internal(
                "External $ref is not supported, only local refs (#/...) are allowed",
            ));
        };
        let mut segments = path.split('/').filter(|segment| !segment.is_empty());
        let Some(group) = segments.next() else {
            return Ok(self.root);
        };
        let name = segments.next().filter(|_| group == self.group);
        let name = name.map(|name| name.replace("~1", "/").replace("~0", "~"));
        name.and_then(|name| self.definitions?.get(&name))
            .ok_or_else(|| Error::internal(format!("Reference not found: {reference}")))
    }

    fn is_endless(&self, reference: &str) -> Result<bool> {
        let mut seen = HashSet::new();
        let mut open = vec![self.resolve(reference)?];
        while let Some(schema) = open.pop() {
            for name in ["anyOf", "oneOf", "allOf"] {
                open.extend(schema[name].as_array().into_iter().flatten());
            }
            if let Some(next) = schema["$ref"].as_str() {
                if next == reference {
                    return Ok(true);
                }
                if seen.insert(next) {
                    open.push(self.resolve(next)?);
                }
            }
        }
        Ok(false)
    }

    fn add_pattern(&mut self, pattern: &str, flags: &str) -> Result<()> {
        if !self.patterns.contains_key(pattern) {
            let regex = Regex::with_flags(pattern, flags).map_err(|error| {
                Error::internal(format!("Invalid regular expression: /{pattern}/: {error}"))
            })?;
            self.patterns.insert(pattern.into(), regex);
        }
        Ok(())
    }

    pub fn matches(&self, pattern: &str, text: &str) -> bool {
        self.patterns
            .get(pattern)
            .is_some_and(|regex| regex.find(text).is_some())
    }

    pub fn check_pattern(&self, pattern: Option<&str>, text: &str) -> Option<SchemaIssue> {
        let pattern = pattern.filter(|pattern| !self.matches(pattern, text))?;
        Some(SchemaIssue::rule(format!(
            "Invalid string: must match pattern /{}/",
            escape_slashes(pattern)
        )))
    }

    fn prepare(&mut self, schema: &'a Value) -> Result<()> {
        let Some(schema) = schema.as_object() else {
            return Ok(());
        };
        self.prepare_own(schema)?;
        for name in ["anyOf", "oneOf", "allOf"] {
            for schema in schema
                .get(name)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                self.prepare(schema)?;
            }
        }
        Ok(())
    }

    fn prepare_own(&mut self, schema: &'a Document) -> Result<()> {
        match schema.get("not") {
            Some(Value::Object(not)) if not.is_empty() => return Ok(()),
            Some(_) => return Err(Error::internal(NOT_NEVER)),
            None => {}
        }
        for (name, message) in UNSUPPORTED {
            if schema.contains_key(name) {
                return Err(Error::internal(message));
            }
        }
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            if self.is_endless(reference)? {
                return Err(Error::internal("Maximum call stack size exceeded"));
            }
            if self.prepared.insert(reference) {
                self.prepare(self.resolve(reference)?)?;
            }
            return Ok(());
        }
        if schema.contains_key("enum") || schema.contains_key("const") {
            return Ok(());
        }
        match schema.get("type") {
            None | Some(Value::Null) => Ok(()),
            Some(Value::Array(kinds)) => kinds
                .iter()
                .try_for_each(|kind| self.prepare_type(schema, kind)),
            Some(kind) => self.prepare_type(schema, kind),
        }
    }

    fn prepare_type(&mut self, schema: &'a Document, kind: &Value) -> Result<()> {
        match kind.as_str() {
            Some("boolean" | "integer" | "null" | "number") => Ok(()),
            Some("string") => {
                let text = |name| schema.get(name).and_then(Value::as_str);
                if let Some(format @ ("credit_card" | "iban" | "jwt")) = text("format") {
                    return Err(Error::not_implemented(&format!(
                        "the format {format} in a JSON schema"
                    )));
                }
                if let Some((_, pattern)) = text("format").and_then(pattern_of) {
                    self.add_pattern(pattern, formats::flags_of(pattern))?;
                }
                match text("pattern") {
                    Some(pattern) => self.add_pattern(pattern, ""),
                    None => Ok(()),
                }
            }
            Some("object" | "record") => {
                let properties = schema.get("properties").and_then(Value::as_object);
                for (_, schema) in properties.into_iter().flatten() {
                    self.prepare(schema)?;
                }
                for (pattern, schema) in object_patterns(schema) {
                    self.add_pattern(pattern, "")?;
                    self.prepare(schema)?;
                }
                if let Some(schema) = schema.get("additionalProperties") {
                    self.prepare(schema)?;
                }
                let names = schema.get("propertyNames");
                if let Some(Value::Object(schema)) = names
                    && !schema.contains_key("type")
                {
                    self.prepare_type(schema, &"string".into())?;
                }
                names.map_or(Ok(()), |schema| self.prepare(schema))
            }
            Some("array") => {
                let (positions, rest) = tuple(schema).unwrap_or((&[], schema.get("items")));
                for schema in positions.iter().chain(rest).chain(schema.get("contains")) {
                    self.prepare(schema)?;
                }
                Ok(())
            }
            _ => Err(Error::internal(format!(
                "Unsupported type: {}",
                to_text(kind)
            ))),
        }
    }
}

fn escape_slashes(pattern: &str) -> String {
    let mut escaped = String::new();
    let (mut is_escaped, mut is_class) = (false, false);
    for char in pattern.chars() {
        match char {
            '/' if !is_escaped && !is_class => escaped.push('\\'),
            '[' if !is_escaped => is_class = true,
            ']' if !is_escaped => is_class = false,
            _ => {}
        }
        is_escaped = char == '\\' && !is_escaped;
        escaped.push(char);
    }
    escaped
}
