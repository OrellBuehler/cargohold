use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
};

use cargohold_contracts::{Document, FieldKind, FlattenedField, Value, js_number, json};
use cargohold_js::{Js, is_space, parse_float, parse_json};
use indexmap::IndexMap;

use super::{
    Format,
    columns::numbered,
    csv::Table,
    fields::{FieldTransformArgs, Transform, Transforms, inline_blocks, log_failure},
};

pub(super) fn unflatten(
    table: &Table,
    fields: &[FlattenedField],
    transforms: &Transforms,
) -> Vec<Document> {
    let mut lists = HashSet::new();
    collect_lists(fields, &mut lists);
    let mut columns: Vec<_> = table.columns.iter().map(String::as_str).collect();
    columns.sort_by_cached_key(|name| sort_key(name));
    let columns: Vec<_> = columns
        .into_iter()
        .filter_map(|name| Column::new(name, fields, &lists, transforms))
        .collect();
    let rows = table.rows.iter();
    rows.filter_map(|row| read_row(row, &columns, fields))
        .collect()
}

fn collect_lists<'a>(fields: &'a [FlattenedField], names: &mut HashSet<&'a str>) {
    for field in fields {
        if let FieldKind::Array(_) | FieldKind::Blocks(_) = field.kind {
            names.extend(field.name());
        }
        for block in inline_blocks(field) {
            collect_lists(&block.flattened_fields, names);
        }
        collect_lists(&field.fields, names);
    }
}

type Letters = Vec<(u8, String)>;

fn sort_key(name: &str) -> (Letters, Option<u64>, Vec<Reverse<bool>>) {
    let (start, number) = match numbered(name).next() {
        Some((start, number, _)) => (start, Some(number.parse().unwrap_or(u64::MAX))),
        None => (name, None),
    };
    let letters = start.chars().map(|letter| {
        let class = match letter {
            _ if letter.is_numeric() => 1,
            _ if letter.is_alphabetic() => 2,
            _ => 0,
        };
        (class, letter.to_lowercase().collect())
    });
    let cases = start.chars().map(|letter| Reverse(letter.is_lowercase()));
    (letters.collect(), number, cases.collect())
}

fn is_number(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|digit| digit.is_ascii_digit())
}

struct Column<'a> {
    name: &'a str,
    relation: Option<Relation>,
    segments: Vec<&'a str>,
    transform: Option<&'a Transform>,
}

enum Relation {
    Id,
    Polymorphic { relation_to: String },
}

impl<'a> Column<'a> {
    fn new(
        name: &'a str,
        fields: &[FlattenedField],
        lists: &HashSet<&str>,
        transforms: &'a Transforms,
    ) -> Option<Self> {
        let segments: Vec<_> = name.split('_').collect();
        let relationship = |name: &str| {
            let mut fields = fields.iter();
            let field = fields.find(|field| {
                field.name() == Some(name) && matches!(field.kind, FieldKind::Relationship(_))
            })?;
            Some(field.relation_to()?.is_polymorphic())
        };
        let mut relation = None;
        if let [start @ .., parent, last] = &*segments
            && let Some(is_polymorphic) = relationship(parent)
        {
            relation = match (*last, is_polymorphic) {
                ("relationTo", true) => return None,
                ("id", true) => {
                    let path = start.iter().chain([parent, &"relationTo"]);
                    let path: Vec<_> = path.copied().collect();
                    Some(Relation::Polymorphic {
                        relation_to: path.join("_"),
                    })
                }
                ("id", false) => Some(Relation::Id),
                _ => None,
            };
        }
        let logical = segments.iter().enumerate().filter(|(index, segment)| {
            let is_index = index
                .checked_sub(1)
                .is_some_and(|index| lists.contains(segments[index]));
            !is_index || !is_number(segment)
        });
        let logical: Vec<_> = logical.map(|(_, segment)| *segment).collect();
        let transform = transforms.get(name);
        Some(Self {
            name,
            relation,
            transform: transform.or_else(|| transforms.get(&logical.join("_"))),
            segments,
        })
    }
}

fn read_row(row: &Document, columns: &[Column], fields: &[FlattenedField]) -> Option<Document> {
    let mut document = Node::empty();
    let mut is_empty = true;
    let mut working = row.clone();
    for column in columns {
        let Some(value) = working.get(column.name).cloned() else {
            continue;
        };
        let relation_to = match &column.relation {
            Some(Relation::Polymorphic { relation_to }) => match working.get(relation_to) {
                Some(relation_to) => Some(relation_to.clone()),
                None => continue,
            },
            _ => None,
        };
        is_empty = false;
        if column.name == "_status" {
            document.child("_status").set(Some(value));
            continue;
        }
        let value = match column.transform {
            None => Some(value),
            Some(transform) => {
                let result = transform.call(FieldTransformArgs {
                    column_name: column.name,
                    data: row,
                    format: Format::Csv,
                    sibling_data: &mut working,
                    sibling_doc: row,
                    value: &value,
                });
                result.unwrap_or_else(|error| {
                    log_failure("beforeImport", column.name, "original value", &error);
                    Some(value)
                })
            }
        };
        let segments = &*column.segments;
        match (&column.relation, relation_to) {
            (None, _) => document.insert(segments, value, fields),
            (Some(_), None) => document.insert(&segments[..segments.len() - 1], value, fields),
            (Some(_), Some(relation_to)) => {
                if let Some(value) = reference(value, relation_to) {
                    document.insert(&segments[..segments.len() - 1], Some(value), fields);
                }
            }
        }
    }
    if is_empty {
        return None;
    }
    let Some(Value::Object(mut document)) = document.into_value() else {
        return Some(Document::new());
    };
    normalize(&mut document, fields);
    Some(document)
}

fn reference(value: Option<Value>, relation_to: Value) -> Option<Value> {
    let value = value?;
    if value.is_null() && relation_to.is_null() {
        return Some(Value::Null);
    }
    let is_set = value.is_truthy() || relation_to.is_truthy();
    is_set.then(|| json!({ "relationTo": relation_to, "value": value }))
}

enum Node {
    List(BTreeMap<u64, Self>),
    Object(IndexMap<String, Self>),
    Value(Option<Value>),
}

impl Node {
    fn empty() -> Self {
        Self::Object(IndexMap::new())
    }

    fn set(&mut self, value: Option<Value>) {
        *self = Self::Value(value);
    }

    fn child(&mut self, name: &str) -> &mut Self {
        let index = name.parse();
        let is_kept = match self {
            Self::List(_) => index.is_ok(),
            Self::Object(_) => true,
            Self::Value(_) => false,
        };
        if !is_kept {
            *self = Self::empty();
        }
        let empty = || Self::Value(None);
        match self {
            Self::List(rows) => rows.entry(index.unwrap_or_default()).or_insert_with(empty),
            Self::Object(children) => children.entry(name.into()).or_insert_with(empty),
            Self::Value(_) => unreachable!(),
        }
    }

    fn row(&mut self, index: &str) -> &mut Self {
        if !matches!(self, Self::List(_)) {
            *self = Self::List(BTreeMap::new());
        }
        self.child(index)
    }

    fn insert(&mut self, path: &[&str], value: Option<Value>, fields: &[FlattenedField]) {
        let mut node = self;
        let mut segments = path;
        loop {
            match segments {
                [] | [""] => return,
                ["", rest @ ..] => segments = rest,
                [name] => return node.child(name).set(value),
                [name, index, slug, field, rest @ ..]
                    if is_number(index)
                        && !slug.is_empty()
                        && !field.is_empty()
                        && is_blocks(fields, name) =>
                {
                    let block = node.child(name).row(index);
                    block.child("blockType").set(Some((*slug).into()));
                    node = block.child(field);
                    if rest.is_empty() {
                        return node.set(value);
                    }
                    if let Self::Value(_) = node {
                        *node = match is_number(rest[0]) {
                            true => Self::List(BTreeMap::new()),
                            false => Self::empty(),
                        };
                    }
                    segments = rest;
                }
                [name, index] if is_number(index) => {
                    return node.child(name).row(index).set(value);
                }
                [name, index, rest @ ..] if is_number(index) => {
                    node = node.child(name).row(index);
                    segments = rest;
                }
                [name, rest @ ..] => {
                    node = node.child(name);
                    if matches!(node, Self::List(_)) {
                        *node = Self::empty();
                    }
                    segments = rest;
                }
            }
        }
    }

    fn into_value(self) -> Option<Value> {
        match self {
            Self::Value(value) => value,
            Self::List(rows) => Some(rows.into_values().filter_map(Self::into_value).collect()),
            Self::Object(children) => {
                let children = children.into_iter();
                let children = children.filter_map(|(name, node)| Some((name, node.into_value()?)));
                Some(Value::Object(children.collect()))
            }
        }
    }
}

fn is_blocks(fields: &[FlattenedField], name: &str) -> bool {
    let mut fields = fields.iter();
    fields.any(|field| field.name() == Some(name) && matches!(field.kind, FieldKind::Blocks(_)))
}

fn normalize(document: &mut Document, fields: &[FlattenedField]) {
    for field in fields {
        let Some(value) = field.name().and_then(|name| document.get_mut(name)) else {
            continue;
        };
        let is_polymorphic = field.relation_to().is_some_and(|to| to.is_polymorphic());
        match (&field.kind, field.has_many()) {
            (FieldKind::Number(_), true) => *value = numbers(value.take()),
            (FieldKind::Relationship(_) | FieldKind::Upload(_), has_many) => {
                *value = match (has_many, is_polymorphic) {
                    (false, false) => continue,
                    (false, true) => whole_reference(value.take()).unwrap_or_default(),
                    (true, false) => ids(value.take()),
                    (true, true) => references(value.take()),
                };
            }
            (FieldKind::RichText(_), _) => read_rich_text(value),
            (FieldKind::Group(_) | FieldKind::Tab(_), _) => {
                if let Value::Object(group) = value {
                    normalize(group, &field.fields);
                }
            }
            (FieldKind::Array(_) | FieldKind::Blocks(_), _) => {
                let rows = value.as_array_mut().into_iter().flatten();
                for row in rows.filter_map(Value::as_object_mut) {
                    let slug = row.get("blockType").and_then(Value::as_str);
                    let mut blocks = inline_blocks(field);
                    match blocks.find(|block| Some(&*block.slug) == slug) {
                        Some(block) => normalize(row, &block.flattened_fields),
                        None => normalize(row, &field.fields),
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_blank(value: &Value) -> bool {
    value.is_null() || value == ""
}

fn parts(text: &str) -> impl Iterator<Item = &str> {
    let parts = text.split(',').map(|part| part.trim_matches(is_space));
    parts.filter(|part| !part.is_empty())
}

fn numbers(value: Value) -> Value {
    let number = |text: &str| Some(parse_float(text)).filter(|number| !number.is_nan());
    let or_zero = |text: &str| js_number(number(text).unwrap_or(0.0));
    match value {
        Value::String(text) if text.contains(',') => parts(&text).map(or_zero).collect(),
        Value::String(text) => number(&text).map(js_number).into_iter().collect(),
        Value::Array(items) => {
            let items = items.into_iter().filter(|item| !is_blank(item));
            let items = items.map(|item| match item {
                Value::String(text) => or_zero(&text),
                item => item,
            });
            items.collect()
        }
        Value::Null => json!([]),
        value => json!([value]),
    }
}

fn ids(value: Value) -> Value {
    match value {
        Value::String(text) if text.contains(',') => parts(&text).collect(),
        Value::Array(items) => items.into_iter().filter(|item| !is_blank(item)).collect(),
        value if is_blank(&value) => value,
        value => json!([value]),
    }
}

fn whole_reference(value: Value) -> Option<Value> {
    let Value::Object(mut reference) = value else {
        return Some(value);
    };
    if !reference.contains_key("value")
        && let Some(id) = reference.shift_remove("id")
    {
        reference.insert("value".into(), id);
    }
    let is_set = |name: &str| reference.get(name).is_some_and(Js::is_truthy);
    let is_whole = is_set("relationTo") && is_set("value");
    (is_whole || !reference.contains_key("relationTo")).then_some(Value::Object(reference))
}

fn references(value: Value) -> Value {
    match value {
        Value::Array(items) => {
            let items = items.into_iter().filter(|item| !item.is_null());
            items.filter_map(whole_reference).collect()
        }
        value => value,
    }
}

fn read_rich_text(value: &mut Value) {
    if let Value::String(text) = value
        && let Ok(parsed) = parse_json(&*text)
    {
        *value = parsed;
    }
    read_node(value);
}

fn read_node(node: &mut Value) {
    const NUMBERS: [&str; 8] = [
        "detail",
        "format",
        "indent",
        "version",
        "value",
        "start",
        "textFormat",
        "textStyle",
    ];
    match node {
        Value::Array(nodes) => nodes.iter_mut().for_each(read_node),
        Value::Object(node) => {
            for (name, value) in node {
                match value {
                    Value::String(text) if NUMBERS.contains(&name.as_str()) => {
                        let number = parse_float(&*text);
                        if !number.is_nan() {
                            *value = js_number(number);
                        }
                    }
                    value => read_node(value),
                }
            }
        }
        _ => {}
    }
}
