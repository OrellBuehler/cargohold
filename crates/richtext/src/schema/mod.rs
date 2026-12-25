mod nodes;
mod types;

use std::fmt::Write;

use cargohold_contracts::{Error, Field, JsonSchemas, Result, SchemaVariant, Value};
use cargohold_fields::js::to_json_text;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::feature::{Loaded, Node};

const HASH: &str = "__LEXICAL_NODE_UNION_HASH__";
const UNION: &str = "LexicalNodes___LEXICAL_NODE_UNION_HASH__";

pub struct NodeSchemaArgs<'a> {
    pub schemas: &'a mut dyn JsonSchemas,
    pub field: &'a Field,
    pub node_union_name: &'static str,
}

impl NodeSchemaArgs<'_> {
    pub fn element(
        &self,
        kind: &str,
        properties: impl IntoIterator<Item = (&'static str, Value)>,
        required: &[&str],
        ts_type: Option<String>,
    ) -> Value {
        let mut schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "type": { "type": "string", "const": kind },
                "children": { "type": "array", "items": { "$ref": reference(UNION) } },
                "direction": {
                    "oneOf": [{ "type": "string", "enum": ["ltr", "rtl"] }, { "type": "null" }],
                    "tsType": "LexicalElementDirection",
                },
                "format": format(),
                "indent": { "type": "integer" },
                "version": version(),
            },
        });
        if let Some(all) = schema["properties"].as_object_mut() {
            all.extend(properties.into_iter().map(|(key, own)| (key.into(), own)));
        }
        let base = ["children", "direction", "format", "indent", "type"];
        schema["required"] = json!([&base, required].concat());
        if let Some(ts_type) = ts_type {
            schema["tsType"] = ts_type.into();
        }
        schema
    }
}

fn reference(name: &str) -> String {
    format!("#/$defs/{name}")
}

fn format() -> Value {
    json!({
        "type": "string",
        "description": "How this element is aligned. Empty string means no explicit alignment.",
        "enum": ["left", "start", "center", "right", "end", "justify", ""],
        "tsType": "LexicalElementFormat",
    })
}

fn version() -> Value {
    json!({
        "type": "integer",
        "deprecated": true,
        "description": "Lexical's internal serialization version for this node type.",
    })
}

fn hash(text: &str) -> String {
    let mut hash = String::new();
    for byte in &Sha256::digest(text)[..4] {
        let _ = write!(hash, "{byte:02X}");
    }
    hash
}

fn has_hash(schema: &Value) -> bool {
    match schema {
        Value::String(text) => text.contains(HASH),
        Value::Array(items) => items.iter().any(has_hash),
        Value::Object(object) => object
            .iter()
            .any(|(key, value)| key.contains(HASH) || has_hash(value)),
        _ => false,
    }
}

fn resolved(schema: &Value, union: &str, suffix: &str) -> Value {
    let text = |text: &String| match text.contains(HASH) {
        true => text.replace(UNION, union).replace(HASH, suffix),
        false => text.clone(),
    };
    match schema {
        Value::String(own) => text(own).into(),
        Value::Array(items) => items
            .iter()
            .map(|item| resolved(item, union, suffix))
            .collect(),
        Value::Object(object) => object
            .iter()
            .map(|(key, value)| (text(key), resolved(value, union, suffix)))
            .collect(),
        other => other.clone(),
    }
}

struct Union {
    schema: Value,
    pending: Vec<(String, Value)>,
}

impl Union {
    fn is_at(&self, schemas: &mut dyn JsonSchemas, name: &str) -> bool {
        let pending = self.pending.iter();
        let pending = pending.map(|(key, schema)| (key.replace(HASH, name), schema));
        let mut parts = [(name.to_string(), &self.schema)]
            .into_iter()
            .chain(pending);
        parts.all(|(key, own)| {
            let there = schemas.definitions().get(&key).cloned();
            there.is_some_and(|there| schemas.is_same_shape(&there, &resolved(own, name, name)))
        })
    }

    fn alias(&self, schemas: &mut dyn JsonSchemas, name: &str) -> Option<String> {
        let own = [name.to_string(), format!("{name}Input")];
        let is_union = |(key, schema): (&String, &Value)| {
            let nodes = schema.get("oneOf")?.as_array()?;
            let is_text = nodes.first()?.get("tsType")? == "SerializedTextNode";
            let count = self.schema["oneOf"].as_array().map(Vec::len);
            (is_text
                && count == Some(nodes.len())
                && !key.starts_with("LexicalNodes_")
                && !own.contains(key))
            .then(|| key.clone())
        };
        let named: Vec<_> = schemas.definitions().iter().filter_map(is_union).collect();
        named.into_iter().find(|name| self.is_at(schemas, name))
    }

    fn add_named(&self, schemas: &mut dyn JsonSchemas, name: &str) -> Result<(String, String)> {
        if let Some(target) = self.alias(schemas, name) {
            let alias = json!({ "$ref": reference(&target), "tsType": target });
            let union = schemas.name_interface(name, &|_| alias.clone())?;
            for (key, _) in &self.pending {
                schemas.definitions().shift_remove(key);
            }
            return Ok((union, target));
        }
        let union = schemas.name_interface(name, &|name| resolved(&self.schema, name, name))?;
        Ok((union.clone(), union))
    }

    fn add_hashed(
        &self,
        schemas: &mut dyn JsonSchemas,
        nodes: &[Value],
    ) -> Result<(String, String)> {
        let hashed = if self.pending.is_empty() {
            json!({ "oneOf": nodes })
        } else {
            json!({ "definitions": self.pending, "oneOf": nodes })
        };
        let mut suffix = hash(&to_json_text(&hashed));
        let is_shared = schemas
            .definitions()
            .contains_key(&format!("LexicalNodes_{suffix}"));
        if schemas.variant() == SchemaVariant::Input && !is_shared {
            suffix += "_Input";
        }
        let union = format!("LexicalNodes_{suffix}");
        let schema = resolved(&self.schema, &union, &suffix);
        let there = schemas.definitions().get(&union);
        if there.is_some_and(|there| to_json_text(there) != to_json_text(&schema)) {
            return Err(Error::configuration(
                "InvalidConfiguration",
                format!(
                    "interfaceName \"{union}\" is also the name generated for a lexical editor without an interfaceName. Give the editor a different interfaceName."
                ),
            ));
        }
        schemas.definitions().insert(union.clone(), schema);
        Ok((union, suffix))
    }
}

pub(crate) fn json_schema(
    loaded: &Loaded,
    interface_name: Option<&str>,
    schemas: &mut dyn JsonSchemas,
    field: &Field,
    is_required: bool,
) -> Result<Value> {
    schemas.add_types(types::CORE);
    let mut args = NodeSchemaArgs {
        schemas,
        field,
        node_union_name: UNION,
    };
    let mut nodes = nodes::built_in(&mut args);
    let mut hashed = nodes.clone();
    let own: Vec<&Node> = loaded.features.iter().flat_map(|one| &one.nodes).collect();
    for node in own {
        let Some(schema) = nodes::schema(node, &mut args)? else {
            continue;
        };
        let key = nodes::hash_key(node, &schema, args.schemas.variant());
        hashed.push(key.unwrap_or_else(|| schema.clone()));
        nodes.push(schema);
    }
    let root = nodes::root(&mut args, is_required);

    let definitions = schemas.definitions().iter();
    let pending = definitions.filter(|(key, _)| key.contains(HASH));
    let mut pending: Vec<_> = pending
        .map(|(key, schema)| (key.clone(), schema.clone()))
        .collect();
    pending.sort_by(|(one, _), (other, _)| one.cmp(other));
    let union = Union {
        schema: json!({ "oneOf": nodes }),
        pending,
    };
    let (name, suffix) = match interface_name {
        Some(name) => union.add_named(schemas, name)?,
        None => union.add_hashed(schemas, &hashed)?,
    };

    let definitions = schemas.definitions();
    let open = definitions
        .iter()
        .filter(|(key, schema)| key.contains(HASH) || has_hash(schema));
    let open: Vec<_> = open.map(|(key, _)| key.clone()).collect();
    for key in open {
        let schema = resolved(&definitions[&key], &name, &suffix);
        if key.contains(HASH) {
            definitions.shift_remove(&key);
        }
        definitions.insert(key.replace(HASH, &suffix), schema);
    }
    Ok(resolved(&root, &name, &suffix))
}
