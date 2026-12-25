use std::{
    collections::{BTreeSet, HashSet},
    slice,
    sync::Arc,
};

use cargohold_contracts::{Document, IdType, Result, SanitizedConfig, Value};
use indexmap::IndexMap;

use super::config_schema;
use crate::inflect::singular;

const BANNER: &str =
    "// Written by `cargohold generate:rust-types`. The next run overwrites changes.\n";
const DERIVE: &str = "#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]\n";
const RESERVED: [&str; 49] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let",
    "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return",
    "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use",
    "virtual", "where", "while", "yield", "union",
];

struct Kind {
    name: String,
    is_nullable: bool,
}

struct Writer<'a> {
    definitions: &'a Document,
    imports: BTreeSet<&'static str>,
    items: Vec<String>,
    names: IndexMap<&'a str, String>,
    used: HashSet<String>,
}

fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = vec![String::new()];
    for (index, char) in chars.iter().enumerate() {
        let previous = index.checked_sub(1).map(|index| chars[index]);
        let next = chars.get(index + 1);
        let starts = char.is_uppercase()
            && previous.is_some_and(|previous| {
                !previous.is_uppercase() || next.is_some_and(|next| next.is_lowercase())
            });
        if starts || !char.is_ascii_alphanumeric() {
            words.push(String::new());
        }
        if char.is_ascii_alphanumeric()
            && let Some(word) = words.last_mut()
        {
            word.push(char.to_ascii_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn type_name(text: &str) -> String {
    let words = words(text).into_iter().map(|word| {
        let (first, rest) = word.split_at(1);
        first.to_ascii_uppercase() + rest
    });
    let name: String = words.collect();
    match name.as_str() {
        "" => "Empty".into(),
        "Self" => "Itself".into(),
        name if name.starts_with(|first: char| first.is_ascii_digit()) => format!("N{name}"),
        _ => name,
    }
}

fn field_name(text: &str) -> String {
    let name = words(text).join("_");
    let start = if text.starts_with('_') || name.starts_with(|first: char| first.is_ascii_digit()) {
        "_"
    } else {
        ""
    };
    let name = format!("{start}{name}");
    match name.as_str() {
        "" => "empty".into(),
        "self" | "super" | "crate" | "_" => format!("{name}_"),
        _ => name,
    }
}

fn unique(name: String, used: &mut HashSet<String>) -> String {
    let mut candidate = name.clone();
    let mut count = 1;
    while !used.insert(candidate.clone()) {
        count += 1;
        candidate = format!("{name}{count}");
    }
    candidate
}

fn renamed(name: &str, original: &str) -> String {
    if name == original {
        String::new()
    } else {
        format!("    #[serde(rename = {original:?})]\n")
    }
}

fn fitted(line: String, broken: impl FnOnce() -> String) -> String {
    if line.trim_end().chars().count() > 100 {
        broken()
    } else {
        line
    }
}

fn property<'a>(schema: &'a Value, name: &str) -> Option<&'a Value> {
    schema.get("properties")?.get(name)
}

fn constant<'a>(schema: &'a Value, name: &str) -> Option<&'a str> {
    property(schema, name)?.get("const")?.as_str()
}

fn kinds(schema: &Value) -> Vec<&str> {
    let kinds = match &schema["type"] {
        Value::Array(kinds) => kinds.as_slice(),
        kind => slice::from_ref(kind),
    };
    let kinds = kinds.iter().filter_map(Value::as_str);
    kinds.filter(|kind| *kind != "null").collect()
}

fn accepts_null(schema: &Value) -> bool {
    match &schema["type"] {
        Value::Array(kinds) => kinds.iter().any(|kind| kind == "null"),
        kind => kind == "null",
    }
}

impl<'a> Writer<'a> {
    fn import(&mut self, name: &'static str) -> String {
        self.imports.insert(name);
        name.into()
    }

    fn definition(&self, reference: &'a str) -> Option<(&'a str, &'a Value)> {
        let key = reference.strip_prefix("#/$defs/")?;
        let key = key.replace("~1", "/").replace("~0", "~");
        let (key, schema) = self.definitions.get_key_value(&key)?;
        Some((key, schema))
    }

    fn resolve(&self, schema: &'a Value) -> &'a Value {
        let reference = schema["$ref"].as_str();
        let definition = reference.and_then(|reference| self.definition(reference));
        definition.map_or(schema, |(_, schema)| schema)
    }

    fn reference(&mut self, reference: &'a str) -> String {
        let Some((key, schema)) = self.definition(reference) else {
            return self.import("Value");
        };
        if let Some(name) = self.names.get(key) {
            return name.clone();
        }
        let title = schema["title"].as_str().unwrap_or(key);
        let name = unique(type_name(title), &mut self.used);
        self.names.insert(key, name.clone());
        name
    }

    fn kind(&mut self, schema: &'a Value, name: &str) -> Kind {
        let schemas = [schema];
        match self.tagged(&schemas, name) {
            Some(name) => Kind {
                name,
                is_nullable: false,
            },
            None => self.plain(schema, name),
        }
    }

    fn plain(&mut self, schema: &'a Value, name: &str) -> Kind {
        let mut is_nullable = accepts_null(schema);
        let name = if let Some(reference) = schema["$ref"].as_str() {
            self.reference(reference)
        } else if let Some(options) = schema["oneOf"].as_array().or(schema["anyOf"].as_array()) {
            is_nullable |= options.iter().any(accepts_null);
            self.choice(options, name)
        } else if let Some(values) = schema["enum"].as_array() {
            is_nullable |= values.contains(&Value::Null);
            self.options(values, name)
        } else if let Some(value) = schema.get("const") {
            self.options(slice::from_ref(value), name)
        } else {
            match kinds(schema).as_slice() {
                ["array"] => self.list(&schema["items"], name),
                ["boolean"] => "bool".into(),
                ["integer"] => "i64".into(),
                ["number"] => "f64".into(),
                ["object"] => self.object(schema, name),
                ["string"] => "String".into(),
                _ => self.import("Value"),
            }
        };
        Kind { name, is_nullable }
    }

    fn list(&mut self, items: &'a Value, name: &str) -> String {
        if let Some(positions) = items.as_array() {
            return if positions.iter().all(|one| one["type"] == "number") {
                format!("[f64; {}]", positions.len())
            } else {
                format!("Vec<{}>", self.import("Value"))
            };
        }
        let mut item_name = singular(name);
        if item_name == name {
            item_name.push_str("Item");
        }
        let item = self.kind(items, &item_name);
        if item.is_nullable {
            format!("Vec<Option<{}>>", item.name)
        } else {
            format!("Vec<{}>", item.name)
        }
    }

    fn options(&mut self, values: &'a [Value], name: &str) -> String {
        let texts: Vec<_> = values.iter().filter_map(Value::as_str).collect();
        if texts.is_empty() || texts.len() < values.iter().filter(|one| !one.is_null()).count() {
            return self.import("Value");
        }
        let name = unique(type_name(name), &mut self.used);
        let mut used = HashSet::new();
        let variants = texts.into_iter().map(|text| {
            let variant = unique(type_name(text), &mut used);
            format!("{}    {variant},\n", renamed(&variant, text))
        });
        let variants: String = variants.collect();
        self.items.push(format!(
            "{}#[serde(crate = \"cargohold::serde\")]\npub enum {name} {{\n{variants}}}\n",
            DERIVE
                .replace("Clone, ", "Clone, Copy, ")
                .replace("PartialEq, ", "PartialEq, Eq, ")
        ));
        name
    }

    fn choice(&mut self, options: &'a [Value], name: &str) -> String {
        let options: Vec<_> = options.iter().filter(|one| one["type"] != "null").collect();
        if let Some(name) = self.tagged(&options, name) {
            return name;
        }
        match options.as_slice() {
            [one] => self.kind(one, name).name,
            [id, document]
                if matches!(kinds(id).as_slice(), ["integer" | "number" | "string"])
                    && document["$ref"].is_string()
                    && self.resolve(document)["type"] == "object" =>
            {
                self.import("Related");
                format!("Related<{}>", self.plain(document, name).name)
            }
            _ => self.import("Value"),
        }
    }

    fn tagged(&mut self, options: &[&'a Value], name: &str) -> Option<String> {
        let tags_of = |tag: &str| {
            let tags = options.iter().map(|one| constant(self.resolve(one), tag));
            tags.collect::<Option<Vec<_>>>()
        };
        let is_relation = options.iter().all(|one| {
            let properties = self.resolve(one)["properties"].as_object();
            properties
                .is_some_and(|properties| properties.len() == 2 && properties.contains_key("value"))
        });
        let (tag, tags) = match tags_of("relationTo") {
            Some(tags) if is_relation => ("tag = \"relationTo\", content = \"value\"", tags),
            _ => ("tag = \"blockType\"", tags_of("blockType")?),
        };
        if tags.is_empty() {
            return None;
        }
        let name = unique(type_name(name), &mut self.used);
        let mut used = HashSet::new();
        let mut variants = String::new();
        for (option, text) in options.iter().zip(tags) {
            let variant = unique(type_name(text), &mut used);
            let inner = format!("{name}{variant}");
            let inner = match property(self.resolve(option), "value") {
                Some(value) if is_relation => self.kind(value, &inner).name,
                _ => self.plain(option, &inner).name,
            };
            variants += &renamed(&variant, text);
            variants += &fitted(format!("    {variant}({inner}),\n"), || {
                format!("    {variant}(\n        {inner},\n    ),\n")
            });
        }
        let head = format!("{DERIVE}#[serde(crate = \"cargohold::serde\", {tag})]\n");
        self.items
            .push(format!("{head}pub enum {name} {{\n{variants}}}\n"));
        Some(name)
    }

    fn object(&mut self, schema: &'a Value, name: &str) -> String {
        let properties = schema["properties"].as_object();
        match properties {
            Some(properties) if schema["additionalProperties"] == false => {
                let name = unique(type_name(name), &mut self.used);
                self.structure(schema, properties, &name);
                name
            }
            _ => self.import("Document"),
        }
    }

    fn structure(&mut self, schema: &'a Value, properties: &'a Document, name: &str) {
        let place = self.items.len();
        let mut used = HashSet::new();
        let mut fields = String::new();
        for (key, property) in properties {
            if key == "blockType" && property.get("const").is_some() {
                continue;
            }
            let mut kind = self.kind(property, &format!("{name}{}", type_name(key)));
            if key == "id" && kind.name == "f64" {
                kind.name = "i64".into();
            }
            let required = schema["required"].as_array();
            let is_required =
                required.is_some_and(|required| required.iter().any(|one| one == key));
            let field = unique(field_name(key), &mut used);
            fields += &renamed(&field, key);
            let is_optional = !is_required || kind.is_nullable;
            if is_optional {
                fields += "    #[serde(skip_serializing_if = \"Option::is_none\")]\n";
                kind.name = format!("Option<{}>", kind.name);
            }
            let raw = if RESERVED.contains(&field.as_str()) {
                "r#"
            } else {
                ""
            };
            fields += &fitted(format!("    pub {raw}{field}: {},\n", kind.name), || {
                format!("    pub {raw}{field}:\n        {},\n", kind.name)
            });
        }
        let head = fitted(format!("pub struct {name} {{\n"), || {
            format!("pub struct {name}\n{{\n")
        });
        let item = format!("{DERIVE}#[serde(crate = \"cargohold::serde\")]\n{head}{fields}}}\n");
        self.items.insert(place, item.replace("{\n}", "{}"));
    }

    fn define(&mut self, key: &str, name: &str) {
        let Some(schema) = self.definitions.get(key) else {
            return;
        };
        if let Some(properties) = schema["properties"].as_object()
            && schema["additionalProperties"] == false
        {
            return self.structure(schema, properties, name);
        }
        if schema["type"] != "array" {
            self.used.remove(name);
        }
        let kind = self.kind(schema, name);
        if kind.name != name {
            self.used.insert(name.into());
            self.items
                .push(format!("pub type {name} = {};\n", kind.name));
        }
    }
}

pub fn generate_rust_types(config: &Arc<SanitizedConfig>, id_type: IdType) -> Result<String> {
    let (schema, _) = config_schema(config, id_type)?;
    let empty = Document::new();
    let mut writer = Writer {
        definitions: schema["$defs"].as_object().unwrap_or(&empty),
        imports: BTreeSet::new(),
        items: Vec::new(),
        names: IndexMap::new(),
        used: ["Document", "Related", "Value", "Option", "String", "Vec"]
            .map(String::from)
            .into(),
    };
    for group in ["collections", "globals"] {
        let entities = schema["properties"][group]["properties"].as_object();
        for entity in entities.into_iter().flat_map(Document::values) {
            if let Some(reference) = entity["$ref"].as_str() {
                writer.reference(reference);
            }
        }
    }
    let mut next = 0;
    while let Some((key, name)) = writer.names.get_index(next) {
        let (key, name) = (*key, name.clone());
        writer.define(key, &name);
        next += 1;
    }
    let imports: Vec<_> = writer.imports.into_iter().collect();
    let imports = match imports.as_slice() {
        [] => "use cargohold::serde::{Deserialize, Serialize};".into(),
        names => format!(
            "use cargohold::{{\n    {},\n    serde::{{Deserialize, Serialize}},\n}};",
            names.join(", ")
        ),
    };
    let items = writer.items.join("\n");
    Ok(format!(
        "{BANNER}#![allow(dead_code)]\n\n{imports}\n\n{items}"
    ))
}
