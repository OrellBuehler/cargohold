use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    rc::Rc,
};

use cargohold_contracts::{Document, Error, Result, Value};

use super::names::safe_name;

type NodeId = usize;
type AstId = usize;

const UNKNOWN: AstId = 0;
const MOST_ITEMS: usize = 20;
const ANY_KEY: &str = "[k: string]";

#[derive(Clone, Debug)]
enum Item {
    Plain(Value),
    Node(NodeId),
}

#[derive(Debug)]
enum Content {
    Object(Vec<(String, Item)>),
    Array(Vec<Item>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    AllOf,
    Any,
    AnyOf,
    Boolean,
    CustomType,
    NamedSchema,
    Null,
    Number,
    Object,
    OneOf,
    String,
    TypedArray,
    Union,
    UnnamedEnum,
    UnnamedSchema,
    UntypedArray,
}

#[derive(Debug)]
struct Node {
    content: Content,
    parent: Option<NodeId>,
    kinds: Vec<Kind>,
    intersection: Option<NodeId>,
}

#[derive(Clone, Debug)]
struct Parameter {
    ast: AstId,
    key: String,
    is_required: bool,
    is_shown: bool,
}

#[derive(Clone, Debug)]
enum Shape {
    Array(AstId),
    Custom(String),
    Interface(Vec<Parameter>),
    Intersection(Vec<AstId>),
    Literal(Value),
    Tuple {
        items: Vec<AstId>,
        least: usize,
        most: Option<usize>,
        spread: Option<AstId>,
    },
    Union(Vec<AstId>),
    Unknown,
    Word(&'static str),
}

#[derive(Clone, Debug)]
struct Ast {
    comment: Option<String>,
    is_deprecated: bool,
    name: Option<String>,
    shape: Shape,
}

#[derive(Default)]
struct Compiler {
    nodes: Vec<Node>,
    asts: Vec<Ast>,
    root: NodeId,
    files: HashMap<String, NodeId>,
    error: Option<String>,
    reference_names: HashMap<NodeId, String>,
    definition_names: HashMap<NodeId, String>,
    parsed: HashMap<(NodeId, Kind), AstId>,
    used_names: HashSet<String>,
    types: HashMap<AstId, Rc<str>>,
}

fn is_index(key: &str) -> Option<u32> {
    key.parse()
        .ok()
        .filter(|index: &u32| index.to_string() == key)
}

impl Compiler {
    fn add(&mut self, content: Content) -> NodeId {
        self.nodes.push(Node {
            content,
            parent: None,
            kinds: Vec::new(),
            intersection: None,
        });
        self.nodes.len() - 1
    }

    fn load(&mut self, value: &Value) -> Item {
        let content = match value {
            Value::Object(entries) => {
                let mut entries: Vec<_> = entries
                    .iter()
                    .map(|(key, value)| (key.clone(), self.load(value)))
                    .collect();
                entries.sort_by_key(|(key, _)| is_index(key).map_or((1, 0), |index| (0, index)));
                Content::Object(entries)
            }
            Value::Array(values) => {
                Content::Array(values.iter().map(|value| self.load(value)).collect())
            }
            _ => return Item::Plain(value.clone()),
        };
        Item::Node(self.add(content))
    }

    fn entries(&self, id: NodeId) -> &[(String, Item)] {
        match &self.nodes[id].content {
            Content::Object(entries) => entries,
            Content::Array(_) => &[],
        }
    }

    fn items(&self, id: NodeId) -> &[Item] {
        match &self.nodes[id].content {
            Content::Array(items) => items,
            Content::Object(_) => &[],
        }
    }

    fn is_object(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].content, Content::Object(_))
    }

    fn get(&self, id: NodeId, key: &str) -> Option<&Item> {
        self.entries(id)
            .iter()
            .find_map(|(name, item)| (name == key).then_some(item))
    }

    fn node(&self, id: NodeId, key: &str) -> Option<NodeId> {
        match self.get(id, key) {
            Some(Item::Node(id)) => Some(*id),
            _ => None,
        }
    }

    fn list(&self, id: NodeId, key: &str) -> Option<&[Item]> {
        self.node(id, key)
            .filter(|id| !self.is_object(*id))
            .map(|id| self.items(id))
    }

    fn plain(&self, id: NodeId, key: &str) -> Option<&Value> {
        match self.get(id, key) {
            Some(Item::Plain(value)) => Some(value),
            _ => None,
        }
    }

    fn text(&self, id: NodeId, key: &str) -> Option<&str> {
        self.plain(id, key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    }

    fn count(&self, id: NodeId, key: &str) -> Option<usize> {
        self.plain(id, key)
            .and_then(Value::as_u64)
            .and_then(|count| usize::try_from(count).ok())
    }

    fn set(&mut self, id: NodeId, key: &str, item: Item) {
        if let Content::Object(entries) = &mut self.nodes[id].content {
            match entries.iter_mut().find(|(name, _)| name == key) {
                Some((_, there)) => *there = item,
                None => entries.push((key.to_owned(), item)),
            }
        }
    }

    fn remove(&mut self, id: NodeId, key: &str) -> Option<Item> {
        let Content::Object(entries) = &mut self.nodes[id].content else {
            return None;
        };
        let position = entries.iter().position(|(name, _)| name == key)?;
        Some(entries.remove(position).1)
    }

    fn value(&self, item: &Item) -> Value {
        match item {
            Item::Plain(value) => value.clone(),
            Item::Node(id) => match &self.nodes[*id].content {
                Content::Array(items) => {
                    Value::Array(items.iter().map(|item| self.value(item)).collect())
                }
                Content::Object(entries) => Value::Object(
                    entries
                        .iter()
                        .map(|(key, item)| (key.clone(), self.value(item)))
                        .collect::<Document>(),
                ),
            },
        }
    }

    fn resolve_all(&mut self) {
        let mut resolved = HashMap::new();
        let mut id = 0;
        while id < self.nodes.len() {
            let children: Vec<_> = match &self.nodes[id].content {
                Content::Object(entries) => entries.iter().map(|(_, item)| item.clone()).collect(),
                Content::Array(items) => items.clone(),
            };
            let children: Vec<_> = children
                .into_iter()
                .map(|item| match item {
                    Item::Node(id) => Item::Node(self.resolve(id, &mut resolved)),
                    item @ Item::Plain(_) => item,
                })
                .collect();
            match &mut self.nodes[id].content {
                Content::Object(entries) => {
                    for ((_, item), child) in entries.iter_mut().zip(children) {
                        *item = child;
                    }
                }
                Content::Array(items) => *items = children,
            }
            id += 1;
        }
    }

    fn resolve(&mut self, id: NodeId, resolved: &mut HashMap<NodeId, NodeId>) -> NodeId {
        if let Some(id) = resolved.get(&id) {
            return *id;
        }
        resolved.insert(id, id);
        let Some(reference) = self.text(id, "$ref").map(str::to_owned) else {
            return id;
        };
        let (file, pointer) = reference.split_once('#').unwrap_or((&reference, ""));
        let mut target = if file.is_empty() {
            self.root
        } else {
            self.file(file)
        };
        for part in pointer.split('/').skip(1) {
            let part = part.replace("~1", "/").replace("~0", "~");
            let Some(next) = self.node(target, &part) else {
                return id;
            };
            target = self.resolve(next, resolved);
        }
        let is_extended = self.entries(id).len() > 1;
        if is_extended {
            let mut entries: Vec<_> = self
                .entries(id)
                .iter()
                .filter(|(key, _)| key != "$ref")
                .cloned()
                .collect();
            for (key, item) in self.entries(target) {
                if !entries.iter().any(|(name, _)| name == key) {
                    entries.push((key.clone(), item.clone()));
                }
            }
            target = self.add(Content::Object(entries));
        }
        self.reference_names.insert(target, reference);
        resolved.insert(id, target);
        target
    }

    fn children(&self, id: NodeId) -> Vec<NodeId> {
        let node = |item: &Item| match item {
            Item::Node(id) => Some(*id),
            Item::Plain(_) => None,
        };
        match &self.nodes[id].content {
            Content::Object(entries) => entries.iter().filter_map(|(_, item)| node(item)).collect(),
            Content::Array(items) => items.iter().filter_map(node).collect(),
        }
    }

    fn file(&mut self, file: &str) -> NodeId {
        if let Some(id) = self.files.get(file) {
            return *id;
        }
        let read = fs::read(file).map_err(|error| error.to_string());
        let schema = read.and_then(|text| {
            serde_json::from_slice(&text).map_err(|error| format!("{file}: {error}"))
        });
        let schema = match schema {
            Ok(schema) => within(&schema, file),
            Err(error) => {
                self.error
                    .get_or_insert(format!("Error opening file \"{file}\": {error}"));
                Value::Object(Document::new())
            }
        };
        let id = match self.load(&schema) {
            Item::Node(id) => id,
            Item::Plain(_) => self.add(Content::Object(Vec::new())),
        };
        self.files.insert(file.to_owned(), id);
        id
    }

    fn link(&mut self) {
        let mut seen = HashSet::new();
        let mut waiting = vec![(self.root, None)];
        while let Some((id, parent)) = waiting.pop() {
            if seen.insert(id) {
                self.nodes[id].parent = parent;
                waiting.extend(
                    self.children(id)
                        .into_iter()
                        .rev()
                        .map(|child| (child, Some(id))),
                );
            }
        }
    }

    fn normalize_all(&mut self) {
        let mut seen = HashSet::new();
        let mut waiting = vec![self.root];
        while let Some(id) = waiting.pop() {
            if seen.insert(id) {
                waiting.extend(self.schemas(id));
                if self.is_object(id) {
                    self.normalize(id);
                }
            }
        }
    }

    fn schemas(&self, id: NodeId) -> Vec<NodeId> {
        let mut schemas = Vec::new();
        for (key, item) in self.entries(id) {
            let Item::Node(child) = item else {
                continue;
            };
            let is_object = self.is_object(*child);
            match key.as_str() {
                "anyOf" | "allOf" | "oneOf" => schemas.extend(self.children(*child)),
                "items" | "dependencies" if !is_object => schemas.extend(self.children(*child)),
                "additionalProperties" | "items" | "additionalItems" | "not" => {
                    schemas.push(*child)
                }
                "id" | "$id" | "$schema" | "title" | "description" | "default" | "required"
                | "enum" | "type" => {}
                _ => schemas.extend(
                    self.children(*child)
                        .into_iter()
                        .filter(|child| self.is_object(*child)),
                ),
            }
        }
        schemas
    }

    fn has_type(&self, id: NodeId, name: &str) -> bool {
        match self.get(id, "type") {
            Some(Item::Plain(value)) => value == name,
            Some(Item::Node(_)) => self
                .list(id, "type")
                .is_some_and(|types| types.iter().any(|one| is_text(one, name))),
            None => false,
        }
    }

    fn is_schema(&self, id: NodeId) -> bool {
        let Some(parent) = self.nodes[id].parent else {
            return true;
        };
        ![
            "$defs",
            "allOf",
            "anyOf",
            "definitions",
            "dependencies",
            "enum",
            "not",
            "oneOf",
            "patternProperties",
            "properties",
            "required",
        ]
        .iter()
        .any(|key| self.node(parent, key) == Some(id))
    }

    fn normalize(&mut self, id: NodeId) {
        let text = |value: &str| Item::Plain(Value::from(value));
        let has_null = |items: Option<&[Item]>| {
            items.is_some_and(|items| {
                items
                    .iter()
                    .any(|item| matches!(item, Item::Plain(value) if value.is_null()))
            })
        };
        if has_null(self.list(id, "enum")) && self.list(id, "type").is_some() {
            let types = self.list(id, "type").unwrap_or_default().to_vec();
            let types = types
                .into_iter()
                .filter(|one| !is_text(one, "null"))
                .collect();
            let types = self.add(Content::Array(types));
            self.set(id, "type", Item::Node(types));
        }
        if let Some([only]) = self.list(id, "type") {
            self.set(id, "type", only.clone());
        }
        let is_object = self.get(id, "properties").is_some()
            || self.has_type(id, "object")
            || self.has_type(id, "any");
        let is_array = self.get(id, "items").is_some()
            || self.has_type(id, "array")
            || self.has_type(id, "any");
        let is_disabled = self.plain(id, "required") == Some(&Value::Bool(false));
        if is_disabled || is_object && self.get(id, "required").is_none() {
            let empty = self.add(Content::Array(Vec::new()));
            self.set(id, "required", Item::Node(empty));
        }
        if self.is_schema(id) {
            if let Some(name) = self.text(id, "id").map(text) {
                self.remove(id, "id");
                self.set(id, "$id", name);
            }
            if self.nodes[id].parent.is_none() {
                if self.text(id, "$id").is_none() {
                    self.set(id, "$id", text("Config"));
                }
            } else if (is_array || is_object)
                && self.text(id, "$id").is_none()
                && self.text(id, "title").is_none()
                && let Some(reference) = self.reference_names.get(&id)
            {
                let name = safe_name(file_name(reference));
                self.set(id, "$id", text(&name));
            }
        }
        if let Some(description) = self.text(id, "description")
            && description.contains("*/")
        {
            let description = description.replace("*/", "* /");
            self.set(id, "description", text(&description));
        }
        if is_array {
            self.normalize_items(id);
        }
        if let Some(definitions) = self.remove(id, "definitions") {
            self.set(id, "$defs", definitions);
        }
        if let Some(only) = self.remove(id, "const") {
            let only = self.add(Content::Array(vec![only]));
            self.set(id, "enum", Item::Node(only));
        }
        self.classify(id);
    }

    fn normalize_items(&mut self, id: NodeId) {
        let limits: Vec<_> = ["minItems", "maxItems"]
            .iter()
            .filter_map(|key| {
                let limit = self.get(id, key)?;
                Some(format!("@{key} {}", plain_text(&self.value(limit))))
            })
            .collect();
        if !limits.is_empty() {
            let limits = limits.join("\n");
            let description = match self.text(id, "description") {
                Some(description) => format!("{description}\n\n{limits}"),
                None => limits,
            };
            self.set(id, "description", Item::Plain(Value::from(description)));
        }
        let least = self.count(id, "minItems").unwrap_or(0);
        self.set(id, "minItems", Item::Plain(Value::from(least)));
        if self
            .count(id, "maxItems")
            .is_some_and(|most| most > least + MOST_ITEMS)
        {
            self.remove(id, "maxItems");
        }
        let most = self.count(id, "maxItems");
        if let Some(item) = self.get(id, "items").cloned()
            && self.list(id, "items").is_none()
            && (most.is_some() || least > 0)
        {
            let length = most.filter(|most| *most > 0).unwrap_or(least);
            if most.is_none() {
                self.set(id, "additionalItems", item.clone());
            }
            let items = self.add(Content::Array(vec![item; length]));
            self.set(id, "items", Item::Node(items));
        }
        if let (Some(items), Some(most)) = (self.list(id, "items"), most)
            && most < items.len()
        {
            let items = items[..most].to_vec();
            let items = self.add(Content::Array(items));
            self.set(id, "items", Item::Node(items));
        }
    }

    fn kinds(&self, id: NodeId) -> Vec<Kind> {
        if self.text(id, "tsType").is_some() {
            return vec![Kind::CustomType];
        }
        let has = |key: &str| self.get(id, key).is_some();
        let kind = self.plain(id, "type").and_then(Value::as_str);
        let is_compound = self.list(id, "type").is_some() || has("anyOf") || has("oneOf");
        let default = self.plain(id, "default").filter(|_| !is_compound);
        let is_plain_object = |key: &str| self.node(id, key).is_some_and(|id| self.is_object(id));
        let matching = [
            (Kind::AllOf, has("allOf")),
            (
                Kind::Any,
                self.entries(id).is_empty() || kind == Some("any"),
            ),
            (Kind::AnyOf, has("anyOf")),
            (
                Kind::Boolean,
                !has("enum") && (kind == Some("boolean") || default.is_some_and(Value::is_boolean)),
            ),
            (
                Kind::NamedSchema,
                has("$id") && (has("patternProperties") || has("properties")),
            ),
            (Kind::Null, kind == Some("null")),
            (
                Kind::Number,
                !has("enum")
                    && (matches!(kind, Some("integer" | "number"))
                        || default.is_some_and(Value::is_number)),
            ),
            (
                Kind::Object,
                kind == Some("object")
                    && !is_plain_object("additionalProperties")
                    && ![
                        "allOf",
                        "anyOf",
                        "oneOf",
                        "patternProperties",
                        "properties",
                        "required",
                    ]
                    .iter()
                    .any(|key| has(key)),
            ),
            (Kind::OneOf, has("oneOf")),
            (
                Kind::String,
                !has("enum") && (kind == Some("string") || default.is_some_and(Value::is_string)),
            ),
            (
                Kind::TypedArray,
                has("items") && (!has("type") || kind == Some("array")),
            ),
            (Kind::Union, self.list(id, "type").is_some()),
            (
                Kind::UnnamedEnum,
                has("enum")
                    && (!has("type")
                        || matches!(kind, Some("boolean" | "integer" | "number" | "string"))),
            ),
            (Kind::UntypedArray, kind == Some("array") && !has("items")),
        ];
        let kinds: Vec<_> = matching
            .into_iter()
            .filter_map(|(kind, is_matching)| is_matching.then_some(kind))
            .collect();
        if kinds.is_empty() {
            vec![Kind::UnnamedSchema]
        } else {
            kinds
        }
    }

    fn define(&mut self, shape: Shape) -> AstId {
        self.asts.push(Ast {
            comment: None,
            is_deprecated: false,
            name: None,
            shape,
        });
        self.asts.len() - 1
    }

    fn parse(&mut self, item: &Item) -> AstId {
        let id = match item {
            Item::Node(id) if self.is_object(*id) => *id,
            Item::Plain(Value::Bool(true)) => return self.define(Shape::Unknown),
            Item::Plain(Value::Bool(false)) => return self.define(Shape::Word("never")),
            _ => return self.define(Shape::Literal(self.value(item))),
        };
        let kinds = self.nodes[id].kinds.clone();
        if let Some(intersection) = self.nodes[id].intersection {
            let ast = self.parse_kind(intersection, Kind::AllOf);
            for kind in kinds {
                let part = self.parse_kind(id, kind);
                if let Shape::Intersection(parts) = &mut self.asts[ast].shape {
                    parts.push(part);
                }
            }
            return ast;
        }
        match kinds.first() {
            Some(kind) => self.parse_kind(id, *kind),
            None => self.define(Shape::Unknown),
        }
    }

    fn parse_all(&mut self, items: &[Item]) -> Vec<AstId> {
        items.iter().map(|item| self.parse(item)).collect()
    }

    fn parse_kind(&mut self, id: NodeId, kind: Kind) -> AstId {
        if let Some(ast) = self.parsed.get(&(id, kind)) {
            return *ast;
        }
        let ast = self.define(Shape::Unknown);
        self.parsed.insert((id, kind), ast);
        let name = self
            .text(id, "title")
            .or_else(|| self.text(id, "$id"))
            .or_else(|| self.definition_names.get(&id).map(String::as_str))
            .map(safe_name);
        self.asts[ast] = Ast {
            comment: self.text(id, "description").map(str::to_owned),
            is_deprecated: self.plain(id, "deprecated") == Some(&Value::Bool(true)),
            name: name.map(|name| self.free_name(name)),
            shape: Shape::Unknown,
        };
        let shape = self.shape(id, ast, kind);
        self.asts[ast].shape = shape;
        ast
    }

    fn free_name(&mut self, name: String) -> String {
        let name = if name.is_empty() {
            "NoName".to_owned()
        } else {
            name
        };
        let mut free = name.clone();
        let mut counter = 1;
        while !self.used_names.insert(free.clone()) {
            free = format!("{name}{counter}");
            counter += 1;
        }
        free
    }

    fn shape(&mut self, id: NodeId, ast: AstId, kind: Kind) -> Shape {
        let list = |compiler: &Self, key: &str| compiler.list(id, key).unwrap_or_default().to_vec();
        match kind {
            Kind::AllOf => {
                let parts = list(self, "allOf");
                Shape::Intersection(self.parse_all(&parts))
            }
            Kind::Any => Shape::Unknown,
            Kind::AnyOf | Kind::OneOf => {
                let key = if kind == Kind::AnyOf {
                    "anyOf"
                } else {
                    "oneOf"
                };
                let parts = list(self, key);
                Shape::Union(self.parse_all(&parts))
            }
            Kind::Boolean => Shape::Word("boolean"),
            Kind::CustomType => {
                Shape::Custom(self.text(id, "tsType").unwrap_or_default().to_owned())
            }
            Kind::NamedSchema | Kind::UnnamedSchema => self.interface(id, ast),
            Kind::Null => Shape::Word("null"),
            Kind::Number => Shape::Word("number"),
            Kind::Object => Shape::Word("object"),
            Kind::String => Shape::Word("string"),
            Kind::TypedArray => match self.list(id, "items").map(<[Item]>::to_vec) {
                Some(items) => {
                    let items = self.parse_all(&items);
                    let spread = match self.get(id, "additionalItems").cloned() {
                        Some(Item::Plain(Value::Bool(false) | Value::Null)) | None => None,
                        Some(item) => Some(self.parse(&item)),
                    };
                    Shape::Tuple {
                        items,
                        least: self.count(id, "minItems").unwrap_or(0),
                        most: self.count(id, "maxItems"),
                        spread,
                    }
                }
                None => {
                    let item = self.get(id, "items").cloned();
                    Shape::Array(item.map_or(UNKNOWN, |item| self.parse(&item)))
                }
            },
            Kind::Union => {
                let types = list(self, "type");
                let parts = types.into_iter().map(|one| self.member(id, one)).collect();
                Shape::Union(parts)
            }
            Kind::UnnamedEnum => {
                let values = list(self, "enum");
                let values = values
                    .iter()
                    .map(|item| self.define(Shape::Literal(self.value(item))))
                    .collect();
                Shape::Union(values)
            }
            Kind::UntypedArray => {
                let least = self.count(id, "minItems").unwrap_or(0);
                let most = self.count(id, "maxItems");
                if least == 0 && most.is_none() {
                    return Shape::Array(UNKNOWN);
                }
                Shape::Tuple {
                    items: vec![UNKNOWN; most.unwrap_or(0).max(least)],
                    least,
                    most,
                    spread: most.is_none().then_some(UNKNOWN),
                }
            }
        }
    }

    fn member(&mut self, id: NodeId, kind: Item) -> AstId {
        let mut entries: Vec<_> = self
            .entries(id)
            .iter()
            .filter(|(key, _)| !["$id", "description", "title", "type"].contains(&key.as_str()))
            .cloned()
            .collect();
        let fits = |default: &Value| match &kind {
            Item::Plain(Value::String(kind)) => match kind.as_str() {
                "array" => default.is_array(),
                "boolean" => default.is_boolean(),
                "integer" | "number" => default.is_number(),
                "null" => default.is_null(),
                "object" => default.is_object(),
                "string" => default.is_string(),
                _ => false,
            },
            _ => false,
        };
        entries.retain(|(key, item)| key != "default" || fits(&self.value(item)));
        entries.push(("type".into(), kind));
        let member = self.add(Content::Object(entries));
        self.classify(member);
        self.parse(&Item::Node(member))
    }

    fn interface(&mut self, id: NodeId, ast: AstId) -> Shape {
        let name = self.asts[ast]
            .name
            .clone()
            .unwrap_or_else(|| "undefined".into());
        let required: Vec<_> = self
            .list(id, "required")
            .unwrap_or_default()
            .iter()
            .map(|item| self.value(item))
            .collect();
        let is_required = |key: &str| required.iter().any(|one| one == key);
        let entries = |compiler: &Self, key: &str| {
            let entries = compiler
                .node(id, key)
                .map(|id| compiler.entries(id).to_vec());
            entries.unwrap_or_default()
        };
        let mut parameters = Vec::new();
        for (key, item) in entries(self, "properties") {
            parameters.push(Parameter {
                ast: self.parse(&item),
                is_required: is_required(&key),
                is_shown: true,
                key,
            });
        }
        let more = match self.get(id, "additionalProperties").cloned() {
            None | Some(Item::Plain(Value::Bool(true))) => Some(Item::Plain(Value::Bool(true))),
            Some(Item::Plain(Value::Bool(false) | Value::Null)) => None,
            item => item,
        };
        let patterns = entries(self, "patternProperties");
        let is_single = patterns.len() == 1
            && matches!(
                self.get(id, "additionalProperties"),
                None | Some(Item::Plain(Value::Bool(false) | Value::Null))
            );
        for (key, item) in patterns {
            let pattern = self.parse(&item);
            let pattern_name = key.replacen("*/", "*\\/", 1);
            self.refer(
                pattern,
                &format!("`{name}`'s JSON-Schema definition\nvia the `patternProperty` \"{pattern_name}\"."),
            );
            parameters.push(Parameter {
                ast: pattern,
                is_required: is_single || is_required(&key),
                is_shown: is_single,
                key: if is_single { ANY_KEY.into() } else { key },
            });
        }
        for (key, item) in entries(self, "$defs") {
            let definition = self.parse(&item);
            self.refer(
                definition,
                &format!("`{name}`'s JSON-Schema\nvia the `definition` \"{key}\"."),
            );
            parameters.push(Parameter {
                ast: definition,
                is_required: is_required(&key),
                is_shown: false,
                key,
            });
        }
        if let Some(item) = more
            && !(is_single && self.get(id, "additionalProperties").is_none())
        {
            let ast = match item {
                Item::Plain(_) => UNKNOWN,
                item => self.parse(&item),
            };
            parameters.push(Parameter {
                ast,
                is_required: true,
                is_shown: true,
                key: ANY_KEY.into(),
            });
        }
        Shape::Interface(parameters)
    }

    fn refer(&mut self, ast: AstId, place: &str) {
        let reference = format!("This interface was referenced by {place}");
        let comment = &mut self.asts[ast].comment;
        *comment = Some(match comment.take() {
            Some(comment) => format!("{comment}\n\n{reference}"),
            None => reference,
        });
    }

    fn classify(&mut self, id: NodeId) {
        let mut kinds = self.kinds(id);
        if kinds.len() > 1 {
            kinds.retain(|kind| *kind != Kind::AllOf);
            let mut entries = Vec::new();
            for key in ["allOf", "$id", "description", "title"] {
                if let Some(item) = self.remove(id, key) {
                    entries.push((key.to_owned(), item));
                }
            }
            let intersection = self.add(Content::Object(entries));
            self.nodes[intersection].parent = Some(id);
            self.nodes[intersection].kinds = vec![Kind::AllOf];
            self.nodes[id].intersection = Some(intersection);
        }
        self.nodes[id].kinds = kinds;
    }

    fn text_of(&mut self, id: AstId) -> Rc<str> {
        if let Some(text) = self.types.get(&id) {
            return Rc::clone(text);
        }
        let text: Rc<str> = match &self.asts[id].name {
            Some(name) => safe_name(name).into(),
            None => self.nameless(id).into(),
        };
        self.types.insert(id, Rc::clone(&text));
        text
    }

    fn texts(&mut self, ids: &[AstId]) -> Vec<Rc<str>> {
        ids.iter().map(|id| self.text_of(*id)).collect()
    }

    fn nameless(&mut self, id: AstId) -> String {
        match self.asts[id].shape.clone() {
            Shape::Array(item) => {
                let item = self.text_of(item);
                if item.ends_with('"') {
                    format!("({item})[]")
                } else {
                    format!("{item}[]")
                }
            }
            Shape::Custom(text) => text,
            Shape::Interface(parameters) => self.interface_text(parameters),
            Shape::Intersection(parts) => either(&self.texts(&parts), " & "),
            Shape::Literal(value) => value.to_string(),
            Shape::Tuple {
                mut items,
                least,
                most,
                mut spread,
            } => {
                if spread.is_none() {
                    if least > items.len() && most.is_none_or(|most| most == 0) {
                        spread = Some(UNKNOWN);
                    }
                    let length = most.unwrap_or(0).max(items.len());
                    items.resize(length, UNKNOWN);
                }
                let spread = spread.map(|spread| format!("...({})[]", self.text_of(spread)));
                let items = self.texts(&items);
                let list = |length: usize| {
                    let spread = spread.as_deref().filter(|_| length == items.len());
                    let items: Vec<_> = items[..length]
                        .iter()
                        .map(|item| &**item)
                        .chain(spread)
                        .collect();
                    format!("[{}]", items.join(", "))
                };
                let lists: Vec<_> = if items.len() > least {
                    (least..=items.len()).map(list).collect()
                } else {
                    vec![list(items.len())]
                };
                lists.join("|")
            }
            Shape::Union(parts) => either(&self.texts(&parts), " | "),
            Shape::Unknown => "unknown".into(),
            Shape::Word(word) => word.into(),
        }
    }

    fn interface_text(&mut self, parameters: Vec<Parameter>) -> String {
        let mut lines = vec!["{".to_owned()];
        for one in parameters {
            if !one.is_shown {
                continue;
            }
            let text = self.text_of(one.ast);
            let ast = &self.asts[one.ast];
            if ast.name.is_none() {
                lines.extend(comment(ast));
            }
            let key = if is_plain_key(&one.key) || one.key == ANY_KEY {
                one.key
            } else {
                Value::from(one.key).to_string()
            };
            let mark = if one.is_required { "" } else { "?" };
            lines.push(format!("{key}{mark}: {text}"));
        }
        lines.push("}".into());
        lines.join("\n")
    }

    fn optimize(&mut self, id: AstId, seen: &mut HashSet<AstId>) -> AstId {
        if !seen.insert(id) {
            return id;
        }
        match self.asts[id].shape.clone() {
            Shape::Array(item) => {
                let item = self.optimize(item, seen);
                self.asts[id].shape = Shape::Array(item);
            }
            Shape::Interface(mut parameters) => {
                for one in &mut parameters {
                    one.ast = self.optimize(one.ast, seen);
                }
                self.asts[id].shape = Shape::Interface(parameters);
            }
            Shape::Union(parts) => {
                let Some(parts) = self.optimize_parts(parts, seen) else {
                    return UNKNOWN;
                };
                self.asts[id].shape = Shape::Union(parts);
            }
            Shape::Intersection(parts) => {
                let Some(parts) = self.optimize_parts(parts, seen) else {
                    return UNKNOWN;
                };
                self.asts[id].shape = Shape::Intersection(parts);
            }
            _ => {}
        }
        id
    }

    fn optimize_parts(
        &mut self,
        parts: Vec<AstId>,
        seen: &mut HashSet<AstId>,
    ) -> Option<Vec<AstId>> {
        let mut parts: Vec<_> = parts
            .into_iter()
            .map(|part| self.optimize(part, seen))
            .collect();
        if parts
            .iter()
            .any(|part| matches!(self.asts[*part].shape, Shape::Unknown))
        {
            return None;
        }
        if parts.iter().any(|part| self.asts[*part].name.is_some()) {
            let first = parts.first().map(|part| self.nameless(*part));
            if parts.iter().all(|part| Some(self.nameless(*part)) == first) {
                parts.retain(|part| self.asts[*part].name.is_some());
            }
        }
        let mut texts = HashSet::new();
        parts.retain(|part| texts.insert(self.text_of(*part)));
        Some(parts)
    }

    fn children_of(&self, id: AstId) -> Vec<AstId> {
        match &self.asts[id].shape {
            Shape::Array(item) => vec![*item],
            Shape::Interface(parameters) => parameters.iter().map(|one| one.ast).collect(),
            Shape::Intersection(parts) | Shape::Union(parts) => parts.clone(),
            Shape::Tuple { items, spread, .. } => items.iter().copied().chain(*spread).collect(),
            _ => Vec::new(),
        }
    }

    fn named_types(&mut self, id: AstId, seen: &mut HashSet<AstId>, output: &mut Vec<String>) {
        if !seen.insert(id) {
            return;
        }
        let is_interface = matches!(self.asts[id].shape, Shape::Interface(_));
        let is_array = matches!(self.asts[id].shape, Shape::Array(_));
        let name = self.asts[id].name.clone().filter(|_| !is_interface);
        let declare = |compiler: &mut Self, output: &mut Vec<String>| {
            if let Some(name) = &name {
                let text = compiler.nameless(id);
                output.extend(comment(&Ast {
                    is_deprecated: false,
                    ..compiler.asts[id].clone()
                }));
                output.push(format!("export type {} = {text}", safe_name(name)));
            }
        };
        if !is_array {
            declare(self, output);
        }
        for child in self.children_of(id) {
            self.named_types(child, seen, output);
        }
        if is_array {
            declare(self, output);
        }
    }

    fn named_interfaces(&mut self, id: AstId, seen: &mut HashSet<AstId>, output: &mut Vec<String>) {
        if !seen.insert(id) {
            return;
        }
        if let Shape::Interface(parameters) = &self.asts[id].shape
            && let Some(name) = &self.asts[id].name
        {
            let (name, parameters) = (safe_name(name), parameters.clone());
            let text = self.interface_text(parameters);
            output.extend(comment(&self.asts[id]));
            output.push(format!("export interface {name} {text}"));
        }
        for child in self.children_of(id) {
            self.named_interfaces(child, seen, output);
        }
    }
}

fn comment(ast: &Ast) -> Vec<String> {
    if ast.comment.is_none() && !ast.is_deprecated {
        return Vec::new();
    }
    let mut lines = vec!["/**".to_owned()];
    if ast.is_deprecated {
        lines.push(" * @deprecated".into());
    }
    if let Some(comment) = &ast.comment {
        lines.extend(comment.split('\n').map(|line| format!(" * {line}")));
    }
    lines.push(" */".into());
    lines
}

fn either(texts: &[Rc<str>], separator: &str) -> String {
    match texts {
        [only] => only.to_string(),
        _ => format!("({})", texts.join(separator)),
    }
}

fn is_plain_key(key: &str) -> bool {
    key.starts_with(|char: char| char.is_ascii_alphabetic() || "_$".contains(char))
        && key
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || "_$".contains(char))
}

pub(super) fn compile(schema: &Value) -> Result<String> {
    let mut compiler = Compiler::default();
    compiler.define(Shape::Unknown);
    let Item::Node(root) = compiler.load(schema) else {
        return Ok(String::new());
    };
    compiler.root = root;
    compiler.resolve_all();
    if let Some(error) = compiler.error {
        return Err(Error::configuration("ResolverError", error));
    }
    compiler.link();
    if let Some(definitions) = compiler.node(root, "$defs") {
        for (name, item) in compiler.entries(definitions).to_vec() {
            if let Item::Node(id) = item {
                compiler.definition_names.entry(id).or_insert(name);
            }
        }
    }
    compiler.normalize_all();
    let ast = compiler.parse(&Item::Node(root));
    let ast = compiler.optimize(ast, &mut HashSet::new());
    let (mut types, mut interfaces) = (Vec::new(), Vec::new());
    compiler.named_types(ast, &mut HashSet::new(), &mut types);
    compiler.named_interfaces(ast, &mut HashSet::new(), &mut interfaces);
    let parts: Vec<_> = [types.join("\n"), interfaces.join("\n")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Ok(parts.join("\n\n"))
}

fn within(schema: &Value, file: &str) -> Value {
    match schema {
        Value::Array(values) => values.iter().map(|value| within(value, file)).collect(),
        Value::Object(entries) => {
            let entries = entries.iter().map(|(key, value)| {
                let value = match value.as_str().filter(|_| key == "$ref") {
                    Some(reference) if reference.starts_with('#') => {
                        format!("{file}{reference}").into()
                    }
                    Some(reference) => {
                        let folder = Path::new(file).parent().unwrap_or(Path::new(""));
                        folder.join(reference).to_string_lossy().into_owned().into()
                    }
                    None => within(value, file),
                };
                (key.clone(), value)
            });
            Value::Object(entries.collect())
        }
        _ => schema.clone(),
    }
}

fn is_text(item: &Item, text: &str) -> bool {
    matches!(item, Item::Plain(value) if value == text)
}

fn plain_text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn file_name(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.replacen(&name[dot..], "", 1),
        _ => name.to_owned(),
    }
}
