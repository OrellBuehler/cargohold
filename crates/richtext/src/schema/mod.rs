mod nodes;
mod types;

use std::fmt::Write;

use cargohold_contracts::{Document, Error, Field, JsonSchemas, Result, SchemaVariant, Value};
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

fn resolved(schema: &str, union: &str, suffix: &str) -> Result<Value> {
    let schema = schema.replace(UNION, union).replace(HASH, suffix);
    serde_json::from_str(&schema).map_err(|error| Error::internal(error.to_string()))
}

struct Union {
    schema: String,
    pending: Vec<(String, String)>,
}

impl Union {
    fn is_at(&self, schemas: &mut dyn JsonSchemas, name: &str) -> Result<bool> {
        let mut parts = vec![(name.to_string(), resolved(&self.schema, name, name)?)];
        for (key, schema) in &self.pending {
            parts.push((key.replace(HASH, name), resolved(schema, name, name)?));
        }
        Ok(parts.iter().all(|(key, own)| {
            let there = schemas.definitions().get(key).cloned();
            there.is_some_and(|there| schemas.is_same_shape(&there, own))
        }))
    }

    fn alias(&self, schemas: &mut dyn JsonSchemas, name: &str) -> Result<Option<String>> {
        let own = [name.to_string(), format!("{name}Input")];
        let is_union = |(key, schema): (&String, &Value)| {
            let first = schema.get("oneOf").and_then(|nodes| nodes.get(0));
            let is_text =
                first.and_then(|node| node.get("tsType")) == Some(&"SerializedTextNode".into());
            (is_text && !key.starts_with("LexicalNodes_") && !own.contains(key))
                .then(|| key.clone())
        };
        let named: Vec<_> = schemas.definitions().iter().filter_map(is_union).collect();
        for name in named {
            if self.is_at(schemas, &name)? {
                return Ok(Some(name));
            }
        }
        Ok(None)
    }

    fn add_named(&self, schemas: &mut dyn JsonSchemas, name: &str) -> Result<(String, String)> {
        if let Some(target) = self.alias(schemas, name)? {
            let alias = json!({ "$ref": reference(&target), "tsType": target });
            let union = schemas.name_interface(name, &|_| alias.clone())?;
            for (key, _) in &self.pending {
                schemas.definitions().shift_remove(key);
            }
            return Ok((union, target));
        }
        let schema = |name: &str| resolved(&self.schema, name, name).unwrap_or_default();
        let union = schemas.name_interface(name, &schema)?;
        Ok((union.clone(), union))
    }

    fn add_hashed(&self, schemas: &mut dyn JsonSchemas, nodes: &str) -> Result<(String, String)> {
        let mut suffix = if self.pending.is_empty() {
            hash(&format!("{{\"oneOf\":[{nodes}]}}"))
        } else {
            let pending = self.pending.iter();
            let pending =
                pending.map(|(key, own)| format!("[{},{own}]", to_json_text(&json!(key))));
            let pending = pending.collect::<Vec<_>>().join(",");
            hash(&format!(
                "{{\"definitions\":[{pending}],\"oneOf\":[{nodes}]}}"
            ))
        };
        let is_shared = schemas
            .definitions()
            .contains_key(&format!("LexicalNodes_{suffix}"));
        if schemas.variant() == SchemaVariant::Input && !is_shared {
            suffix += "_Input";
        }
        let union = format!("LexicalNodes_{suffix}");
        let schema = resolved(&self.schema, &union, &suffix)?;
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
    let mut hashed: Vec<_> = nodes.iter().map(to_json_text).collect();
    let own: Vec<&Node> = loaded.features.iter().flat_map(|one| &one.nodes).collect();
    for node in own {
        let Some(schema) = nodes::schema(node, &mut args)? else {
            continue;
        };
        let key = nodes::hash_key(node, &schema, args.schemas.variant());
        hashed.push(to_json_text(key.as_ref().unwrap_or(&schema)));
        nodes.push(schema);
    }
    let root = nodes::root(&mut args, is_required);

    let definitions = schemas.definitions().iter();
    let pending = definitions.filter(|(key, _)| key.contains(HASH));
    let mut pending: Vec<_> = pending
        .map(|(key, schema)| (key.clone(), to_json_text(schema)))
        .collect();
    pending.sort();
    let union = Union {
        schema: to_json_text(&json!({ "oneOf": nodes })),
        pending,
    };
    let (name, suffix) = match interface_name {
        Some(name) => union.add_named(schemas, name)?,
        None => union.add_hashed(schemas, &hashed.join(","))?,
    };

    let definitions = std::mem::take(schemas.definitions());
    let mut finished = Document::new();
    let mut moved = Vec::new();
    for (key, schema) in definitions {
        let text = to_json_text(&schema);
        let schema = if text.contains(HASH) {
            resolved(&text, &name, &suffix)?
        } else {
            schema
        };
        if key.contains(HASH) {
            moved.push((key.replace(HASH, &suffix), schema));
        } else {
            finished.insert(key, schema);
        }
    }
    finished.extend(moved);
    *schemas.definitions() = finished;
    resolved(&to_json_text(&root), &name, &suffix)
}
