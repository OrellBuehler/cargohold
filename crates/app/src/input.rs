use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
};

use cargohold_contracts::{
    Document, Entity, EntityConfig, Error, FieldError, I18n, IdType, PathSegment, Result,
    SanitizedConfig, SchemaPurpose, SchemaVariant, Value, json,
};

use cargohold_fields::{SchemaIssue, check_schema};

use crate::types::entity_schema;

const REFERENCE: &str = "#/$defs/";
const SMALLEST_SHARED: usize = 64;

fn map_nodes(node: Value, visit: &dyn Fn(&mut Document)) -> Value {
    match node {
        Value::Array(items) => items
            .into_iter()
            .map(|item| map_nodes(item, visit))
            .collect(),
        Value::Object(object) => {
            let mut object: Document = object
                .into_iter()
                .map(|(key, value)| (key, map_nodes(value, visit)))
                .collect();
            visit(&mut object);
            object.into()
        }
        node => node,
    }
}

fn is_required(schema: &Document, name: &str) -> bool {
    let required = schema.get("required").and_then(Value::as_array);
    required.is_some_and(|required| required.iter().any(|one| one == name))
}

fn has_type(schema: &Document, name: &str) -> bool {
    match schema.get("type") {
        Some(Value::Array(types)) => types.iter().any(|one| one == name),
        Some(own) => own == name,
        None => false,
    }
}

fn collapse_optional(schema: &mut Document) {
    let required: Vec<_> = schema
        .get("required")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    for (name, property) in properties {
        let Some(property) = property.as_object_mut() else {
            continue;
        };
        if let Some(types) = property.get("type").and_then(Value::as_array)
            && !required.contains(&Value::from(name.as_str()))
        {
            let mut types = types.iter().filter(|one| *one != "null");
            if let (Some(only), None) = (types.next(), types.next())
                && (only == "array" || only == "object")
            {
                let only = only.clone();
                property.insert("type".into(), only);
            }
        }
        collapse_optional(property);
        if let Some(items) = property.get_mut("items").and_then(Value::as_object_mut) {
            collapse_optional(items);
        }
    }
}

fn point(schema: &Document, purpose: SchemaPurpose) -> Option<Value> {
    let [longitude, latitude] = schema.get("items")?.as_array()?.as_slice() else {
        return None;
    };
    if !has_type(schema, "array") || longitude["type"] != "number" || latitude["type"] != "number" {
        return None;
    }
    let is_nullable = schema.get("type").is_some_and(Value::is_array) && has_type(schema, "null");
    let description = schema.get("description").and_then(Value::as_str);
    let description = description
        .filter(|text| !text.is_empty())
        .unwrap_or("Geographic coordinates (longitude, latitude)");
    let properties = match purpose {
        SchemaPurpose::Validation => json!({ "latitude": latitude, "longitude": longitude }),
        SchemaPurpose::Discovery => json!({
            "latitude": { "type": "number", "description": "Latitude coordinate" },
            "longitude": { "type": "number", "description": "Longitude coordinate" },
        }),
    };
    Some(json!({
        "type": if is_nullable { json!(["object", "null"]) } else { json!("object") },
        "description": description,
        "properties": properties,
        "required": ["longitude", "latitude"],
    }))
}

fn points_to_objects(
    schema: &Value,
    purpose: SchemaPurpose,
    is_field: bool,
    is_branch: bool,
) -> Value {
    let Some(object) = schema.as_object() else {
        return schema.clone();
    };
    if is_field && let Some(point) = point(object, purpose) {
        return if is_branch {
            json!({ "anyOf": [schema, point] })
        } else {
            point
        };
    }
    let mut changed = object.clone();
    if let Some(properties) = object.get("properties").and_then(Value::as_object) {
        let properties: Document = properties
            .iter()
            .map(|(name, property)| {
                let property = points_to_objects(property, purpose, true, is_branch);
                (name.clone(), property)
            })
            .collect();
        changed.insert("properties".into(), properties.into());
    }
    if purpose == SchemaPurpose::Validation
        && let Some(branches) = object.get("anyOf").and_then(Value::as_array)
    {
        let branches: Value = branches
            .iter()
            .map(|branch| points_to_objects(branch, purpose, is_field, true))
            .collect();
        changed.insert("anyOf".into(), branches);
    }
    if let Some(items @ Value::Object(_)) = object.get("items") {
        let items = points_to_objects(items, purpose, false, is_branch);
        changed.insert("items".into(), items);
    }
    changed.into()
}

fn without_deprecated(node: &mut Document) {
    let hidden: Vec<String> = node
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(name, property)| {
            property.get("deprecated") == Some(&Value::Bool(true)) && !is_required(node, name)
        })
        .map(|(name, _)| name.clone())
        .collect();
    if let Some(properties) = node.get_mut("properties").and_then(Value::as_object_mut) {
        properties.retain(|name, _| !hidden.contains(name));
    }
}

fn without_leftovers(node: &mut Document) {
    node.shift_remove("tsType");
    let description = node.get("description").and_then(Value::as_str);
    if description.is_some_and(|text| text.contains("block-interface-name-collisions")) {
        node.shift_remove("description");
    }
    if node.contains_key("const") {
        node.shift_remove("type");
    }
}

fn merge_unions(node: &mut Document) {
    for keyword in ["oneOf", "anyOf"] {
        let members = node.get(keyword).and_then(Value::as_array);
        if let Some(merged) = members.and_then(|members| merge_members(members)) {
            node.shift_remove(keyword);
            node.extend(merged);
        }
    }
}

fn merge_members(members: &[Value]) -> Option<Document> {
    let properties: Vec<_> = members
        .iter()
        .filter_map(|member| member.get("properties")?.as_object())
        .collect();
    if members.len() < 2 || properties.len() != members.len() {
        return None;
    }
    let without = |member: &Value, name: &str| {
        let mut member = member.clone();
        if let Some(properties) = member["properties"].as_object_mut() {
            properties.shift_remove(name);
        }
        member.to_string()
    };
    for name in properties[0].keys() {
        let values: Option<Vec<_>> = properties
            .iter()
            .map(|properties| properties.get(name)?.get("const").cloned())
            .collect();
        let Some(values) = values else {
            continue;
        };
        let first = without(&members[0], name);
        if members[1..]
            .iter()
            .any(|member| without(member, name) != first)
        {
            continue;
        }
        let mut unique = Vec::new();
        for value in values {
            if !unique.contains(&value) {
                unique.push(value);
            }
        }
        if unique.len() < 2 {
            continue;
        }
        let mut merged = members[0].as_object()?.clone();
        let property = merged["properties"][name].as_object_mut()?;
        property.shift_remove("const");
        property.insert("enum".into(), unique.into());
        return Some(merged);
    }
    None
}

fn is_shareable(node: &Value) -> bool {
    let Some(schema) = node.as_object() else {
        return false;
    };
    let is_set = |name| {
        schema.get(name).is_some_and(|value| {
            !matches!(value, Value::Null | Value::Bool(false)) && *value != json!("")
        })
    };
    !schema.contains_key("$ref")
        && (schema.get("oneOf").is_some_and(Value::is_array)
            || schema.get("anyOf").is_some_and(Value::is_array)
            || is_set("properties")
            || is_set("items")
            || schema.get("description").is_some_and(Value::is_string))
}

fn count_shared(node: &Value, counts: &mut HashMap<String, usize>) {
    if is_shareable(node) {
        let key = node.to_string();
        if key.encode_utf16().count() >= SMALLEST_SHARED {
            *counts.entry(key).or_default() += 1;
        }
    }
    match node {
        Value::Array(items) => items.iter().for_each(|item| count_shared(item, counts)),
        Value::Object(object) => object.values().for_each(|item| count_shared(item, counts)),
        _ => {}
    }
}

struct Sharing {
    counts: HashMap<String, usize>,
    names: HashMap<String, String>,
    entries: Document,
}

impl Sharing {
    fn share(&mut self, node: Value) -> Value {
        if is_shareable(&node) {
            let key = node.to_string();
            if self.counts.get(&key).is_some_and(|count| *count > 1) {
                let count = self.names.len();
                let name = self.names.entry(key).or_insert_with(|| {
                    let name = format!("shared_{count}");
                    self.entries.insert(name.clone(), node);
                    name
                });
                return json!({ "$ref": format!("{REFERENCE}{name}") });
            }
        }
        match node {
            Value::Array(items) => items.into_iter().map(|item| self.share(item)).collect(),
            Value::Object(object) => object
                .into_iter()
                .map(|(key, value)| (key, self.share(value)))
                .collect::<Document>()
                .into(),
            node => node,
        }
    }
}

fn share_definitions(schema: Value) -> Value {
    let mut counts = HashMap::new();
    count_shared(&schema, &mut counts);
    if counts.values().all(|count| *count < 2) {
        return schema;
    }
    let mut sharing = Sharing {
        counts,
        names: HashMap::new(),
        entries: Document::new(),
    };
    let mut shared = sharing.share(schema);
    match shared.get_mut("$defs").and_then(Value::as_object_mut) {
        Some(definitions) => definitions.extend(sharing.entries),
        None => shared["$defs"] = sharing.entries.into(),
    }
    shared
}

fn short_name(name: &str, definition: &Value) -> String {
    let text = |key: &str| {
        let property = definition.get("properties")?.get(key)?;
        property.get("const")?.as_str().map(String::from)
    };
    let members = definition.get("anyOf").or_else(|| definition.get("oneOf"));
    let is_node = |member: &Value| {
        member.get("$ref").is_some()
            || member
                .get("properties")
                .is_some_and(|properties| properties.get("type").is_some())
    };
    let is_node_union = members
        .and_then(Value::as_array)
        .is_some_and(|members| members.iter().any(is_node));
    text("blockType")
        .or_else(|| text("type"))
        .or_else(|| is_node_union.then(|| "node".into()))
        .unwrap_or_else(|| match name.rsplit_once('_') {
            Some((start, hash))
                if hash.len() >= 6 && hash.chars().all(|char| char.is_ascii_hexdigit()) =>
            {
                start.into()
            }
            _ => name.into(),
        })
}

fn shorten_names(schema: Value) -> Value {
    let Some(definitions) = schema.get("$defs").and_then(Value::as_object) else {
        return schema;
    };
    if definitions.is_empty() {
        return schema;
    }
    let mut used = BTreeMap::<String, usize>::new();
    let names: HashMap<String, String> = definitions
        .iter()
        .map(|(name, definition)| {
            let short = short_name(name, definition);
            let count = used.entry(short.clone()).or_default();
            *count += 1;
            let short = if *count == 1 {
                short
            } else {
                format!("{short}{count}")
            };
            (name.clone(), short)
        })
        .collect();
    let mut schema = map_nodes(schema, &|node| {
        let reference = node.get("$ref").and_then(Value::as_str);
        let name = reference.and_then(|reference| names.get(reference.strip_prefix(REFERENCE)?));
        if let Some(name) = name {
            node.insert("$ref".into(), format!("{REFERENCE}{name}").into());
        }
    });
    if let Some(definitions) = schema["$defs"].as_object_mut() {
        *definitions = std::mem::take(definitions)
            .into_iter()
            .map(|(name, definition)| (names.get(&name).cloned().unwrap_or(name), definition))
            .collect();
    }
    schema
}

pub fn input_schema(
    config: &SanitizedConfig,
    id_type: IdType,
    entity: &EntityConfig,
    purpose: SchemaPurpose,
) -> Result<Value> {
    let mut schema = entity_schema(config, id_type, entity, SchemaVariant::Input, Some(purpose))?;
    let is_shown = purpose == SchemaPurpose::Discovery;
    if is_shown && let Some(schema) = schema.as_object_mut() {
        collapse_optional(schema);
    }
    schema = points_to_objects(&schema, purpose, false, false);
    if is_shown {
        schema = map_nodes(schema, &without_deprecated);
    }
    schema = map_nodes(schema, &without_leftovers);
    schema = map_nodes(schema, &merge_unions);
    Ok(shorten_names(share_definitions(schema)))
}

fn without_required(schema: &Value) -> Value {
    let Some(object) = schema.as_object() else {
        return schema.clone();
    };
    let record = |value: &Value| match value {
        Value::Object(schemas) => schemas
            .iter()
            .map(|(name, schema)| (name.clone(), without_required(schema)))
            .collect::<Document>()
            .into(),
        value => value.clone(),
    };
    object
        .iter()
        .filter(|(key, _)| *key != "required")
        .map(|(key, value)| {
            let value = match (key.as_str(), value) {
                ("$defs" | "properties", value) => record(value),
                ("anyOf" | "oneOf" | "items", Value::Array(schemas)) => {
                    schemas.iter().map(without_required).collect()
                }
                ("additionalProperties" | "items", value) => without_required(value),
                (_, value) => value.clone(),
            };
            (key.clone(), value)
        })
        .collect::<Document>()
        .into()
}

fn branch_order(issues: &[SchemaIssue]) -> (usize, Reverse<usize>, usize) {
    let names = ["blockType", "relationTo", "type"].map(PathSegment::from);
    let is_name = |issue: &&SchemaIssue| issue.path.last().is_some_and(|last| names.contains(last));
    let deepest = issues.iter().map(|issue| issue.path.len()).max();
    (
        issues.iter().filter(is_name).count(),
        Reverse(deepest.unwrap_or_default()),
        issues.len(),
    )
}

fn useful_issues(
    issues: &[SchemaIssue],
    parents: &[PathSegment],
) -> Vec<(Vec<PathSegment>, String)> {
    let mut found = Vec::new();
    for issue in issues {
        let path = [parents, &issue.path].concat();
        let branches = issue.branches().unwrap_or_default().iter();
        let closest = branches
            .filter(|branch| !branch.is_empty())
            .min_by_key(|branch| branch_order(branch));
        match closest {
            Some(branch) => found.extend(useful_issues(branch, &path)),
            None => found.push((path, issue.message.clone())),
        }
    }
    let mut unique = Vec::new();
    for issue in found {
        if unique.len() < 10 && !unique.contains(&issue) {
            unique.push(issue);
        }
    }
    unique
}

pub fn check_input(
    config: &SanitizedConfig,
    id_type: IdType,
    i18n: &I18n,
    entity: &EntityConfig,
    is_partial: bool,
    data: &Document,
) -> Result<()> {
    let mut schema = input_schema(config, id_type, entity, SchemaPurpose::Validation)?;
    if is_partial {
        schema = without_required(&schema);
    }
    let checked = check_schema(&schema, Some(&data.clone().into()))?;
    if checked.issues.is_empty() {
        return Ok(());
    }
    let errors = useful_issues(&checked.issues, &[])
        .into_iter()
        .map(|(path, message)| FieldError {
            label: None,
            locale: None,
            message,
            path: path
                .iter()
                .fold("data".into(), |path, segment| match segment {
                    PathSegment::Index(index) => format!("{path}[{index}]"),
                    PathSegment::Key(key) => format!("{path}.{key}"),
                }),
            table_name: None,
        })
        .collect();
    let entity = match entity {
        EntityConfig::Collection(collection) => Entity::Collection(&collection.slug),
        EntityConfig::Global(global) => Entity::Global(&global.slug),
    };
    Err(Error::validation(i18n, Some(entity), None, errors))
}
