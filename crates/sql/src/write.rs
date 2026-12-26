use std::collections::HashSet;

use cargohold_contracts::{Document, Error, Result, Value, js_date_string, now_iso};
use http::StatusCode;
use indexmap::{IndexMap, IndexSet};

use crate::{
    layout::{BlockNode, ColumnNode, Node, NodeKind, Rows, Stored},
    sql::value_text,
};

pub(crate) type Row<'a> = IndexMap<&'a str, Cell>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cell {
    Value(Value),
    Add(f64),
}

#[derive(Debug, Default)]
pub(crate) struct Target<'a> {
    pub row: Row<'a>,
    pub locales: IndexMap<String, Row<'a>>,
    pub arrays: IndexMap<&'a str, Vec<Self>>,
    pub choices: IndexMap<&'a str, Vec<Choice>>,
}

#[derive(Debug)]
pub(crate) struct Choice {
    pub locale: Option<String>,
    pub order: usize,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub path: String,
    pub locale: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Item {
    pub spot: Spot,
    pub order: Option<usize>,
    pub value: Value,
}

#[derive(Debug)]
pub(crate) struct Related {
    pub spot: Spot,
    pub order: Option<usize>,
    pub to: String,
    pub id: Value,
}

#[derive(Debug, Default)]
pub(crate) struct Side<'a> {
    pub texts: Vec<Item>,
    pub numbers: Vec<Item>,
    pub relations: Vec<Related>,
    pub blocks: IndexMap<&'a str, Vec<Target<'a>>>,
}

#[derive(Debug, Default)]
pub(crate) struct Push<'a> {
    pub locales: Vec<String>,
    pub path: String,
    pub rows: Vec<(Target<'a>, Side<'a>)>,
}

#[derive(Debug, Default)]
pub(crate) struct Writes<'a> {
    pub main: Target<'a>,
    pub side: Side<'a>,
    pub pushes: IndexMap<&'a str, Push<'a>>,
    pub relation_pushes: Vec<Related>,
    pub relation_removals: Vec<Related>,
    pub cleared_texts: Vec<Spot>,
    pub cleared_numbers: Vec<Spot>,
    pub cleared_relations: Vec<Spot>,
    pub cleared_choices: IndexMap<&'a str, Vec<Option<String>>>,
    pub cleared_blocks: IndexSet<&'a str>,
    pub cleared_prefixes: IndexSet<String>,
}

#[derive(Clone, Copy, Default)]
struct Level<'p> {
    path: &'p str,
    forced_locale: Option<&'p str>,
    within_locale: Option<&'p str>,
    in_rows: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Mode<'p> {
    pub atomic: bool,
    pub restoring: bool,
    pub blank_locales: &'p [String],
}

pub(crate) fn writes<'a>(rows: &'a Rows, data: Document, mode: Mode<'_>) -> Result<Writes<'a>> {
    let mut writer = Writer {
        mode,
        out: Writes::default(),
    };
    let mut main = Target::default();
    writer.nodes(&rows.fields, data, Level::default(), &mut main)?;
    writer.out.main = main;
    Ok(writer.out)
}

struct Writer<'a, 'p> {
    mode: Mode<'p>,
    out: Writes<'a>,
}

fn items(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        value => vec![value],
    }
}

fn operation(value: &mut Value, name: &str) -> Option<Value> {
    value.as_object_mut()?.swap_remove(name)
}

pub(crate) fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

pub(crate) fn expand_dotted_keys(data: &mut Document) -> bool {
    let dotted: Vec<String> = data
        .keys()
        .filter(|key| key.contains('.'))
        .cloned()
        .collect();
    let mut expanded = false;
    for key in dotted {
        let (Some(value), Some((name, rest))) = (data.shift_remove(&key), key.split_once('.'))
        else {
            continue;
        };
        if key
            .split('.')
            .any(|part| part.is_empty() || part == "__proto__")
        {
            continue;
        }
        let nested = data.entry(name).or_insert(Value::Null);
        if !nested.is_object() {
            *nested = Value::Object(Document::new());
        }
        if let Some(nested) = nested.as_object_mut() {
            nested.insert(rest.into(), value);
            expanded = true;
        }
    }
    expanded
}

fn public_id(known: &mut HashSet<String>, row: &mut Document, table: &str) -> Result<Value> {
    let invalid = |message: String| Error::api(message, StatusCode::BAD_REQUEST);
    let id = match row.swap_remove("id") {
        None | Some(Value::Null) => {
            return Err(invalid(
                "Array and block rows require a public ID.".to_string(),
            ));
        }
        Some(id @ (Value::String(_) | Value::Number(_))) => id,
        Some(_) => {
            return Err(invalid(
                "Array and block public IDs must be strings or numbers.".to_string(),
            ));
        }
    };
    let text = id.as_str().map_or_else(|| id.to_string(), str::to_string);
    if !known.insert(text) {
        return Err(invalid(format!(
            "Duplicate public row ID in table {table}."
        )));
    }
    Ok(id)
}

fn by_locale(
    is_localized: bool,
    locale: Option<&str>,
    value: Value,
) -> Vec<(Option<String>, Value)> {
    if !is_localized {
        return vec![(locale.map(Into::into), value)];
    }
    match value {
        Value::Object(values) => values
            .into_iter()
            .map(|(locale, value)| (Some(locale), value))
            .collect(),
        _ => Vec::new(),
    }
}

impl<'a> Writer<'a, '_> {
    fn nodes(
        &mut self,
        nodes: &'a [Node],
        mut data: Document,
        level: Level<'_>,
        target: &mut Target<'a>,
    ) -> Result<()> {
        if !nodes.iter().any(|node| data.contains_key(&node.name)) {
            expand_dotted_keys(&mut data);
        }
        for node in nodes {
            let value = data.swap_remove(&node.name);
            self.node(node, value, level, target)?;
        }
        Ok(())
    }

    fn node(
        &mut self,
        node: &'a Node,
        value: Option<Value>,
        level: Level<'_>,
        target: &mut Target<'a>,
    ) -> Result<()> {
        let path = format!("{}{}", level.path, node.name);
        if let NodeKind::Blocks(blocks) = &node.kind {
            if value.is_some() || level.in_rows || self.mode.restoring {
                self.blocks(node, blocks, value.unwrap_or_default(), &path, level)?;
            }
            return Ok(());
        }
        if let NodeKind::Column(column) = &node.kind {
            return self.column(node, column, value, level, target);
        }
        let Some(value) = value else {
            return Ok(());
        };
        match &node.kind {
            NodeKind::Array(rows) => self.array(node, rows, value, &path, level, target)?,
            NodeKind::Group(nodes) => {
                for (locale, value) in by_locale(node.is_localized, None, value) {
                    let Value::Object(value) = value else {
                        continue;
                    };
                    let nested = Level {
                        path: &format!("{path}."),
                        forced_locale: locale.as_deref().or(level.forced_locale),
                        within_locale: locale.as_deref().or(level.within_locale),
                        ..level
                    };
                    self.nodes(nodes, value, nested, target)?;
                }
            }
            NodeKind::Choices(table) => {
                let choices = target.choices.entry(table).or_default();
                let mut cleared =
                    (!level.in_rows).then(|| self.out.cleared_choices.entry(table).or_default());
                for (locale, value) in by_locale(node.is_localized, level.within_locale, value) {
                    if !matches!(value, Value::Null | Value::Array(_)) {
                        continue;
                    }
                    if let Some(cleared) = &mut cleared {
                        cleared.push(locale.clone());
                    }
                    if let Value::Array(values) = value {
                        choices.extend(values.into_iter().enumerate().map(|(index, value)| {
                            Choice {
                                locale: locale.clone(),
                                order: index + 1,
                                value,
                            }
                        }));
                    }
                }
            }
            NodeKind::Related { to, has_many, .. } => {
                for (locale, value) in by_locale(node.is_localized, level.within_locale, value) {
                    let spot = Spot {
                        path: path.clone(),
                        locale,
                    };
                    self.related(to.as_deref(), *has_many, value, &spot);
                }
            }
            NodeKind::Texts | NodeKind::Numbers => {
                for (locale, value) in by_locale(node.is_localized, level.within_locale, value) {
                    let spot = Spot {
                        path: path.clone(),
                        locale,
                    };
                    let (list, cleared) = match &node.kind {
                        NodeKind::Texts => (&mut self.out.side.texts, &mut self.out.cleared_texts),
                        _ => (&mut self.out.side.numbers, &mut self.out.cleared_numbers),
                    };
                    match value {
                        Value::Array(values) if !values.is_empty() => {
                            list.extend(values.into_iter().enumerate().map(|(index, value)| {
                                Item {
                                    spot: spot.clone(),
                                    order: Some(index + 1),
                                    value,
                                }
                            }));
                        }
                        Value::Array(_) | Value::Null => cleared.push(spot),
                        _ => {}
                    }
                }
            }
            NodeKind::Blocks(_) | NodeKind::Column(_) | NodeKind::Join(_) => {}
        }
        Ok(())
    }

    fn column(
        &self,
        node: &'a Node,
        column: &ColumnNode,
        value: Option<Value>,
        level: Level<'_>,
        target: &mut Target<'a>,
    ) -> Result<()> {
        if node.is_localized {
            let Some(Value::Object(mut values)) = value else {
                return Ok(());
            };
            if values.is_empty() {
                let locales = self.mode.blank_locales.iter().cloned();
                values.extend(locales.map(|locale| (locale, Value::Null)));
            }
            for (locale, value) in values {
                let row = target.locales.entry(locale).or_default();
                if let Some(cell) = self.cell(node, column, Some(value))? {
                    row.insert(&node.key, cell);
                }
            }
            return Ok(());
        }
        let row = match level.forced_locale {
            Some(locale) => target.locales.entry(locale.into()).or_default(),
            None => &mut target.row,
        };
        if let Some(cell) = self.cell(node, column, value)? {
            row.insert(&node.key, cell);
        }
        Ok(())
    }

    fn cell(&self, node: &Node, column: &ColumnNode, value: Option<Value>) -> Result<Option<Cell>> {
        let is_date = matches!(column.stored, Stored::Date | Stored::DateOnly(_));
        let is_update_time = is_date && node.key == "updatedAt";
        let Some(mut value) = value else {
            return Ok(is_update_time.then(|| Cell::Value(now_iso().into())));
        };
        let value = match &column.stored {
            Stored::Date | Stored::DateOnly(_) => match value {
                Value::Null if is_update_time => return Ok(None),
                Value::Number(number) => {
                    js_date_string(number.as_f64().unwrap_or_default() as i64).into()
                }
                value => value,
            },
            Stored::Number => {
                if let Some(amount) = value.get("$inc").and_then(Value::as_f64) {
                    if !self.mode.atomic {
                        return Err(Error::api(
                            "The passed data must not contain any nested fields for atomic writes",
                            StatusCode::INTERNAL_SERVER_ERROR,
                        ));
                    }
                    return Ok(Some(Cell::Add(amount)));
                }
                value
            }
            Stored::Related(_) => match operation(&mut value, "id") {
                Some(id) if is_truthy(&id) => id,
                _ => value,
            },
            Stored::Text if !value.is_string() && is_truthy(&value) => value.to_string().into(),
            _ => value,
        };
        Ok(Some(Cell::Value(value)))
    }

    fn related(&mut self, to: Option<&str>, has_many: bool, mut value: Value, spot: &Spot) {
        let is_empty = value.is_null() || value.as_array().is_some_and(Vec::is_empty);
        if is_empty {
            self.out.cleared_relations.push(spot.clone());
            return;
        }
        let relation = |order: Option<usize>, item: Value| {
            let (slug, id) = match (to, item) {
                (Some(to), item) => (to.to_string(), item),
                (None, Value::Object(mut item)) => {
                    let slug = value_text(&item.swap_remove("relationTo")?);
                    (slug.unwrap_or_default(), item.swap_remove("value")?)
                }
                (None, _) => return None,
            };
            let id = match id {
                Value::Object(mut document) => document.swap_remove("id")?,
                id => id,
            };
            (to.is_none() || is_truthy(&id)).then(|| Related {
                spot: spot.clone(),
                order,
                to: slug,
                id,
            })
        };
        if has_many {
            let pushed = operation(&mut value, "$push");
            let removed = operation(&mut value, "$remove");
            if pushed.is_some() || removed.is_some() {
                let related = |value: Option<Value>| {
                    let items = value.map(items).unwrap_or_default();
                    items.into_iter().filter_map(|item| relation(None, item))
                };
                self.out.relation_pushes.extend(related(pushed));
                self.out.relation_removals.extend(related(removed));
                return;
            }
        }
        let relations = items(value)
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| relation(has_many.then_some(index + 1), item));
        self.out.side.relations.extend(relations);
    }

    fn array(
        &mut self,
        node: &'a Node,
        rows: &'a Rows,
        value: Value,
        path: &str,
        level: Level<'_>,
        target: &mut Target<'a>,
    ) -> Result<()> {
        let prefix = format!("{path}.");
        for (locale, mut value) in by_locale(node.is_localized, None, value) {
            let within_locale = locale.as_deref().or(level.within_locale);
            if let Some(pushed) = operation(&mut value, "$push") {
                if !level.in_rows {
                    let pushed = self.pushed_rows(rows, pushed, within_locale)?;
                    let push = self.out.pushes.entry(&rows.table).or_default();
                    push.path.clone_from(&prefix);
                    push.locales.extend(locale);
                    push.rows.extend(pushed);
                    continue;
                }
                value = Value::Array(items(pushed));
            }
            if node.is_localized && !value.is_array() {
                continue;
            }
            if !level.in_rows {
                self.out.cleared_prefixes.insert(prefix.clone());
            }
            let mut written = Vec::new();
            if let Value::Array(values) = value {
                let mut known = HashSet::new();
                for (index, value) in values.into_iter().enumerate() {
                    let path = format!("{prefix}{index}.");
                    let row = self.array_row(rows, value, index, &path, within_locale, &mut known);
                    written.push(row?);
                }
            }
            target
                .arrays
                .entry(&rows.table)
                .or_default()
                .extend(written);
        }
        Ok(())
    }

    fn array_row(
        &mut self,
        rows: &'a Rows,
        value: Value,
        index: usize,
        path: &str,
        locale: Option<&str>,
        known: &mut HashSet<String>,
    ) -> Result<Target<'a>> {
        let Value::Object(mut value) = value else {
            return Err(Error::internal(format!(
                "A row of {} is not an object.",
                rows.table
            )));
        };
        let mut target = Target::default();
        let mut set = |key, value| target.row.insert(key, Cell::Value(value));
        set("_order", (index + 1).into());
        if rows.has_uuid {
            set("_uuid", public_id(known, &mut value, &rows.table)?);
        }
        if let Some(locale) = locale.filter(|_| rows.has_locale) {
            set("_locale", locale.into());
        }
        let level = Level {
            path,
            within_locale: locale,
            in_rows: true,
            ..Level::default()
        };
        self.nodes(&rows.fields, value, level, &mut target)?;
        Ok(target)
    }

    fn pushed_rows(
        &self,
        rows: &'a Rows,
        pushed: Value,
        locale: Option<&str>,
    ) -> Result<Vec<(Target<'a>, Side<'a>)>> {
        let mut known = HashSet::new();
        let pushed = items(pushed).into_iter().enumerate();
        pushed
            .map(|(index, value)| {
                let mut writer = Writer {
                    mode: self.mode,
                    out: Writes::default(),
                };
                let row = writer.array_row(rows, value, index, "", locale, &mut known)?;
                Ok((row, writer.out.side))
            })
            .collect()
    }

    fn blocks(
        &mut self,
        node: &'a Node,
        blocks: &'a [BlockNode],
        value: Value,
        path: &str,
        level: Level<'_>,
    ) -> Result<()> {
        self.clear_blocks(blocks);
        if !level.in_rows {
            self.out.cleared_prefixes.insert(format!("{path}."));
        }
        for (locale, value) in by_locale(node.is_localized, None, value) {
            let within_locale = locale.as_deref().or(level.within_locale);
            let Value::Array(values) = value else {
                continue;
            };
            let mut known: IndexMap<&str, HashSet<String>> = IndexMap::new();
            for (index, value) in values.into_iter().enumerate() {
                let Value::Object(mut value) = value else {
                    continue;
                };
                let block = blocks
                    .iter()
                    .find(|block| value.get("blockType") == Some(&block.slug.as_str().into()));
                let Some(BlockNode { rows, .. }) = block else {
                    continue;
                };
                let mut target = Target::default();
                let mut set = |key, value| target.row.insert(key, Cell::Value(value));
                set("_order", (index + 1).into());
                set("_path", path.into());
                if rows.has_uuid {
                    let known = known.entry(&rows.table).or_default();
                    set("_uuid", public_id(known, &mut value, &rows.table)?);
                }
                if let Some(locale) = within_locale.filter(|_| rows.has_locale) {
                    set("_locale", locale.into());
                }
                let level = Level {
                    path: &format!("{path}.{index}."),
                    within_locale,
                    in_rows: true,
                    ..Level::default()
                };
                self.nodes(&rows.fields, value, level, &mut target)?;
                let written = self.out.side.blocks.entry(&rows.table).or_default();
                written.push(target);
            }
        }
        Ok(())
    }

    fn clear_blocks(&mut self, blocks: &'a [BlockNode]) {
        for block in blocks {
            if self.out.cleared_blocks.insert(&block.rows.table) {
                self.clear_nested_blocks(&block.rows.fields);
            }
        }
    }

    fn clear_nested_blocks(&mut self, nodes: &'a [Node]) {
        for node in nodes {
            match &node.kind {
                NodeKind::Array(rows) => self.clear_nested_blocks(&rows.fields),
                NodeKind::Blocks(blocks) => self.clear_blocks(blocks),
                NodeKind::Group(nodes) => self.clear_nested_blocks(nodes),
                _ => {}
            }
        }
    }
}

fn has_pushed_rows(data: &Document) -> bool {
    data.iter().any(|(name, value)| {
        name.starts_with("$push") || value.as_object().is_some_and(has_pushed_rows)
    })
}

pub(crate) fn is_single_row_update(nodes: &[Node], data: &Document) -> bool {
    is_main_row_only(nodes, data) && !has_pushed_rows(data)
}

pub(crate) fn is_main_row_only(nodes: &[Node], data: &Document) -> bool {
    let mut is_known = false;
    for (name, value) in data {
        let Some(node) = nodes.iter().find(|node| node.name == *name) else {
            continue;
        };
        is_known = true;
        if node.is_localized {
            return false;
        }
        let is_simple = match &node.kind {
            NodeKind::Array(rows) => value.get("$push").is_some_and(|pushed| {
                let rows_are_simple = |row: &Value| {
                    row.as_object()
                        .is_some_and(|row| is_main_row_only(&rows.fields, row))
                };
                match pushed {
                    Value::Array(pushed) => pushed.iter().all(rows_are_simple),
                    pushed => rows_are_simple(pushed),
                }
            }),
            NodeKind::Column(_) | NodeKind::Join(_) => true,
            NodeKind::Group(nodes) => value
                .as_object()
                .is_none_or(|group| is_main_row_only(nodes, group)),
            _ => false,
        };
        if !is_simple {
            return false;
        }
    }
    if !is_known && data.keys().any(|key| key.contains('.')) {
        let mut expanded = data.clone();
        return !expand_dotted_keys(&mut expanded) || is_main_row_only(nodes, &expanded);
    }
    true
}

impl<'a> Side<'a> {
    fn is_empty(&self) -> bool {
        self.texts.is_empty()
            && self.numbers.is_empty()
            && self.relations.is_empty()
            && self.blocks.is_empty()
    }

    pub fn adopt(&mut self, side: Self, prefix: &str) {
        let adopt = |spot: &mut Spot| spot.path.insert_str(0, prefix);
        let mut side = side;
        for item in side.texts.iter_mut().chain(&mut side.numbers) {
            adopt(&mut item.spot);
        }
        for relation in &mut side.relations {
            adopt(&mut relation.spot);
        }
        self.texts.extend(side.texts);
        self.numbers.extend(side.numbers);
        self.relations.extend(side.relations);
        for (table, mut targets) in side.blocks {
            for target in &mut targets {
                if let Some(Cell::Value(Value::String(path))) = target.row.get_mut("_path") {
                    path.insert_str(0, prefix);
                }
            }
            self.blocks.entry(table).or_default().extend(targets);
        }
    }
}

impl Writes<'_> {
    pub fn is_simple(&self) -> bool {
        self.main.locales.is_empty()
            && self.main.arrays.is_empty()
            && self.main.choices.is_empty()
            && self.side.is_empty()
            && self.pushes.is_empty()
            && self.relation_pushes.is_empty()
            && self.relation_removals.is_empty()
            && self.cleared_texts.is_empty()
            && self.cleared_numbers.is_empty()
            && self.cleared_relations.is_empty()
            && self.cleared_blocks.is_empty()
            && self.cleared_prefixes.is_empty()
    }
}
