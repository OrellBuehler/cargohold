use std::{cell::Cell, collections::HashMap};

use cargohold_contracts::{
    Document, Joins, Result, Select, SelectMode, Value, js_date_string, js_number, json,
};
use cargohold_fields::parse_date;

use crate::{
    joins::{JoinPlace, JoinRead},
    layout::{Entity, Node, NodeKind, Relations, Rows, Stored},
    schema::{Column, ColumnKind},
    sql::Sql,
    store::Store,
    write::is_truthy,
};

const MAX_ARGUMENTS: usize = 100;
const ROW_COLUMNS: [&str; 5] = ["id", "_order", "_uuid", "_locale", "_path"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Selection<'s> {
    All,
    Nothing,
    Some(&'s Document, SelectMode),
}

impl<'s> Selection<'s> {
    pub fn new(select: Option<&'s Select>) -> Self {
        match select {
            Some(select) => Self::Some(&select.0, select.mode()),
            None => Self::All,
        }
    }

    pub fn child(self, name: &str) -> Self {
        let Self::Some(select, mode) = self else {
            return self;
        };
        match (select.get(name), mode) {
            (Some(Value::Object(child)), mode) => Self::Some(child, mode),
            (Some(value), SelectMode::Include) if is_truthy(value) => Self::All,
            (_, SelectMode::Include) | (Some(Value::Bool(false)), SelectMode::Exclude) => {
                Self::Nothing
            }
            (_, SelectMode::Exclude) => Self::All,
        }
    }

    fn node(self, node: &Node) -> Self {
        let is_value = match &node.kind {
            NodeKind::Column(column) => column.stored != Stored::Choice,
            _ => is_list(node),
        };
        match self {
            Self::Some(select, SelectMode::Exclude)
                if is_value && select.contains_key(&node.name) =>
            {
                Self::Nothing
            }
            _ => self.child(&node.name),
        }
    }
}

fn is_list(node: &Node) -> bool {
    matches!(
        node.kind,
        NodeKind::Numbers | NodeKind::Related { .. } | NodeKind::Texts
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Reading<'s> {
    pub selection: Selection<'s>,
    pub joins: Option<&'s Joins>,
    pub locale: Option<&'s str>,
    pub versions: bool,
    pub drafts: bool,
}

impl<'s> Reading<'s> {
    pub fn new(select: Option<&'s Select>) -> Self {
        Self {
            selection: Selection::new(select),
            joins: Some(&Joins::Disabled),
            locale: None,
            versions: false,
            drafts: false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Plan<'a> {
    entity: &'a Entity,
    locales: &'a [String],
    default_locale: &'a String,
    root: RowPlan<'a>,
    blocks: Vec<(usize, &'a str, RowPlan<'a>)>,
    texts: Option<usize>,
    numbers: Option<usize>,
    relations: Option<usize>,
}

#[derive(Debug)]
struct RowPlan<'a> {
    id_kind: ColumnKind,
    columns: Vec<Sql>,
    locale_columns: Vec<Sql>,
    locales: Option<usize>,
    nodes: Vec<ReadNode<'a>>,
}

#[derive(Debug)]
struct ReadNode<'a> {
    node: &'a Node,
    kind: ReadKind<'a>,
}

#[derive(Debug)]
enum ReadKind<'a> {
    Array(usize, RowPlan<'a>),
    Blocks,
    Choices(usize),
    Column(usize, &'a ColumnKind),
    Group(Vec<ReadNode<'a>>),
    Join(usize, Option<usize>, Box<JoinRead>),
    List(bool),
}

struct Builder<'a, 's> {
    store: &'a Store,
    entity: &'a Entity,
    reading: Reading<'s>,
    aliases: Cell<usize>,
    selections: Vec<(&'a Rows, Selection<'s>)>,
    lists: Lists,
}

#[derive(Default)]
struct Lists {
    texts: bool,
    numbers: bool,
    relations: bool,
}

impl<'a> Plan<'a> {
    pub fn new(store: &'a Store, entity: &'a Entity, reading: Reading<'_>) -> Result<Self> {
        let selection = reading.selection;
        let mut builder = Builder {
            store,
            entity,
            reading,
            aliases: Cell::new(0),
            selections: Vec::new(),
            lists: Lists::default(),
        };
        builder.collect(&entity.rows.fields, selection);
        let alias = "doc";
        let mut root = builder.row(&entity.rows, selection, alias, 0, &["id"])?;
        let blocks: Vec<_> = std::mem::take(&mut builder.selections)
            .into_iter()
            .map(|(rows, selection)| {
                let plan = builder.row(rows, selection, "block", 1, &ROW_COLUMNS)?;
                Ok((rows.table.as_str(), plan))
            })
            .collect::<Result<_>>()?;
        let parent = |sql: &mut Sql| {
            sql.push(" = ").column(alias, "id");
        };
        let mut list = |table: Option<&String>, is_used: bool, value: Sql, order: &str| {
            let table = table.filter(|_| is_used)?;
            let columns = &store.schema.table(table)?.columns;
            let locale = match columns.contains_key("locale") {
                true => "item.\"locale\"",
                false => "null",
            };
            let mut row = Sql::default();
            row.rows()
                .array()
                .push("item.\"path\", ")
                .push(locale)
                .push(", ")
                .append(value)
                .push(") order by ");
            row.push(order).push(") from ").table(table);
            row.push(" item where item.\"parent_id\"");
            parent(&mut row);
            row.end_rows();
            root.columns.push(row);
            Some(root.columns.len() - 1)
        };
        let order = "item.\"order\"";
        let Lists {
            texts,
            numbers,
            relations,
        } = builder.lists;
        let texts = list(entity.texts.as_ref(), texts, "item.\"text\"".into(), order);
        let numbers = list(
            entity.numbers.as_ref(),
            numbers,
            output(&ColumnKind::Numeric, "item.\"number\"".into()),
            order,
        );
        let targets = entity.relations.as_ref().filter(|_| relations);
        let relations = targets.and_then(|relations| {
            let mut target = Sql::from("case");
            for (index, column) in relations.targets.values().enumerate() {
                target.push(" when ").column("item", &column.name);
                target.push(" is not null then ").array();
                target.push(&format!("{index}, "));
                target.append(read_column("item", column)).push(")");
            }
            target.push(" end");
            list(Some(&relations.table), true, target, order)
        });
        let blocks = blocks.into_iter().map(|(rows, plan)| {
            let mut sql = plan.list("block", rows);
            sql.push(" where ").column("block", "_parent_id");
            parent(&mut sql);
            sql.end_rows();
            root.columns.push(sql);
            (root.columns.len() - 1, rows, plan)
        });
        let blocks = blocks.collect();
        Ok(Self {
            entity,
            locales: &store.schema.locales,
            default_locale: store.default_locale(),
            root,
            blocks,
            texts,
            numbers,
            relations,
        })
    }

    pub fn expression(&self) -> Sql {
        row_of(&self.root.columns)
    }

    pub fn document(&self, value: Value) -> Document {
        let mut row = self.root.data(value);
        let id = convert(&self.root.id_kind, std::mem::take(&mut row.values[0]));
        let mut items = |slot: Option<usize>| match slot {
            Some(slot) => by_path(std::mem::take(&mut row.values[slot])),
            None => HashMap::new(),
        };
        let texts = items(self.texts);
        let numbers = items(self.numbers);
        let mut relations = items(self.relations);
        if let Some(targets) = &self.entity.relations {
            for (_, target) in relations.values_mut().flatten() {
                *target = related(targets, std::mem::take(target));
            }
        }
        let mut blocks: HashMap<String, Vec<BlockRow>> = HashMap::new();
        for (index, (slot, _, plan)) in self.blocks.iter().enumerate() {
            for value in array(std::mem::take(&mut row.values[*slot])) {
                let mut data = plan.data(value);
                let Value::String(path) = std::mem::take(&mut data.values[4]) else {
                    continue;
                };
                blocks
                    .entry(path)
                    .or_default()
                    .push(BlockRow { index, data });
            }
        }
        for rows in blocks.values_mut() {
            rows.sort_by_key(|row| row.data.order());
        }
        let mut document = Document::new();
        document.insert("id".into(), id);
        let mut reader = Reader {
            plan: self,
            texts,
            numbers,
            relations,
            blocks,
        };
        reader.fields(&self.root.nodes, &mut row, Place::default(), &mut document);
        document
    }
}

fn row_of(columns: &[Sql]) -> Sql {
    let build = |columns: &[Sql]| {
        let mut sql = Sql::default();
        sql.array()
            .append(Sql::joined(", ", columns.iter().cloned()))
            .push(")");
        sql
    };
    if columns.len() <= MAX_ARGUMENTS {
        return build(columns);
    }
    build(&columns.chunks(MAX_ARGUMENTS).map(build).collect::<Vec<_>>())
}

fn values_of(value: Value, length: usize) -> Vec<Value> {
    let values = array(value);
    if length <= MAX_ARGUMENTS {
        return values;
    }
    values.into_iter().flat_map(array).collect()
}

fn array(value: Value) -> Vec<Value> {
    match value {
        Value::Array(values) => values,
        _ => Vec::new(),
    }
}

fn text(value: Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

fn by_path(value: Value) -> Items {
    let mut items = Items::new();
    for item in array(value) {
        if let Ok([Value::String(path), locale, value]) = <[Value; 3]>::try_from(array(item)) {
            items.entry(path).or_default().push((text(locale), value));
        }
    }
    items
}

fn related(relations: &Relations, value: Value) -> Value {
    let mut target = array(value).into_iter();
    let (Some(index), Some(id)) = (target.next(), target.next()) else {
        return Value::Null;
    };
    let index = index.as_u64().unwrap_or_default() as usize;
    match relations.targets.get_index(index) {
        Some((slug, column)) => json!({ "relationTo": slug, "value": convert(&column.kind, id) }),
        None => Value::Null,
    }
}

fn number(value: Value) -> Value {
    match &value {
        Value::Number(number) if number.is_i64() => value,
        Value::Number(number) => js_number(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => text.parse().map_or(Value::Null, js_number),
        _ => value,
    }
}

pub fn js_numbers(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().map(js_numbers).collect(),
        Value::Number(_) => number(value),
        Value::Object(fields) => fields
            .into_iter()
            .map(|(name, value)| (name, js_numbers(value)))
            .collect(),
        value => value,
    }
}

pub(crate) fn convert(kind: &ColumnKind, value: Value) -> Value {
    match (kind, value) {
        (ColumnKind::Json, Value::String(text)) => {
            text.parse().map_or_else(|_| text.into(), js_numbers)
        }
        (ColumnKind::Numeric, value) => number(value),
        (ColumnKind::Boolean, value @ (Value::Number(_) | Value::String(_))) => (value == 1).into(),
        (ColumnKind::Timestamp, Value::String(text)) => {
            let (seconds, fraction) = text.split_once('.').unwrap_or((&text, ""));
            let time = seconds.split_once('T').map(|(_, time)| time.len());
            if time == Some(8) && fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                let milliseconds: String = fraction.chars().chain("000".chars()).take(3).collect();
                return format!("{seconds}.{milliseconds}Z").into();
            }
            parse_date(&text).map_or(text, js_date_string).into()
        }
        (_, value) => value,
    }
}

impl<'a, 's> Builder<'a, 's> {
    fn collect(&mut self, nodes: &'a [Node], selection: Selection<'s>) {
        for node in nodes {
            let selection = selection.node(node);
            if selection == Selection::Nothing {
                continue;
            }
            match &node.kind {
                NodeKind::Array(rows) => self.collect(&rows.fields, selection),
                NodeKind::Group(nodes) => self.collect(nodes, selection),
                NodeKind::Blocks(blocks) => {
                    for block in blocks {
                        self.collect_block(&block.rows, selection.child(&block.slug));
                    }
                }
                NodeKind::Numbers => self.lists.numbers = true,
                NodeKind::Related { .. } => self.lists.relations = true,
                NodeKind::Texts => self.lists.texts = true,
                NodeKind::Choices(_) | NodeKind::Column(_) | NodeKind::Join(_) => {}
            }
        }
    }

    fn collect_block(&mut self, rows: &'a Rows, selection: Selection<'s>) {
        let known = self
            .selections
            .iter_mut()
            .find(|(known, _)| known.table == rows.table);
        let selection = match known {
            Some((known, selected)) if !known.fits_table && rows.fits_table => {
                *known = rows;
                if *selected != selection {
                    *selected = Selection::All;
                }
                *selected
            }
            Some((_, known)) if *known == Selection::All || *known == selection => return,
            Some((_, known)) => {
                *known = Selection::All;
                Selection::All
            }
            None => {
                self.selections.push((rows, selection));
                selection
            }
        };
        self.collect(&rows.fields, selection);
    }

    fn row(
        &self,
        rows: &'a Rows,
        selection: Selection<'s>,
        alias: &str,
        depth: usize,
        fixed: &[&str],
    ) -> Result<RowPlan<'a>> {
        let table = self.store.schema.table(&rows.table);
        let columns =
            fixed.iter().map(
                |key| match table.and_then(|table| table.columns.get(*key)) {
                    Some(column) => read_column(alias, column),
                    None => "null".into(),
                },
            );
        let mut plan = RowPlan {
            id_kind: rows.id_kind(&self.store.schema).clone(),
            columns: columns.collect(),
            locale_columns: vec!["loc.\"_locale\"".into()],
            locales: None,
            nodes: Vec::new(),
        };
        plan.nodes = self.nodes(&rows.fields, selection, alias, depth, "", &mut plan)?;
        if let Some(locales) = &rows.locales
            && plan.locale_columns.len() > 1
        {
            let mut sql = Sql::default();
            sql.rows();
            sql.append(row_of(&plan.locale_columns)).push(") from ");
            sql.table(locales)
                .push(" loc where loc.\"_parent_id\" = ")
                .column(alias, "id")
                .end_rows();
            plan.locales = Some(plan.columns.len());
            plan.columns.push(sql);
        }
        Ok(plan)
    }

    fn nodes(
        &self,
        nodes: &'a [Node],
        selection: Selection<'s>,
        alias: &str,
        depth: usize,
        path: &str,
        plan: &mut RowPlan<'a>,
    ) -> Result<Vec<ReadNode<'a>>> {
        let mut read = Vec::with_capacity(nodes.len());
        for node in nodes {
            let selection = if is_list(node) {
                selection.child(&node.name)
            } else {
                selection.node(node)
            };
            let is_selected = selection != Selection::Nothing;
            let mut add = |sql: Sql| {
                plan.columns.push(sql);
                plan.columns.len() - 1
            };
            let kind = match &node.kind {
                NodeKind::Array(rows) if is_selected => {
                    let nested = format!("row{depth}");
                    let row = self.row(rows, selection, &nested, depth + 1, &ROW_COLUMNS[..4])?;
                    let mut sql = row.list(&nested, &rows.table);
                    sql.push(" where ").column(&nested, "_parent_id");
                    sql.push(" = ").column(alias, "id").end_rows();
                    ReadKind::Array(add(sql), row)
                }
                NodeKind::Blocks(_) if is_selected => ReadKind::Blocks,
                NodeKind::Choices(table) if is_selected => {
                    let has_locale = self
                        .store
                        .schema
                        .table(table)
                        .is_some_and(|table| table.columns.contains_key("locale"));
                    let locale = if has_locale {
                        "item.\"locale\""
                    } else {
                        "null"
                    };
                    let mut sql = Sql::default();
                    sql.rows().array().push(locale);
                    sql.push(", item.\"value\") order by item.\"order\") from ");
                    sql.table(table).push(" item where item.\"parent_id\" = ");
                    sql.column(alias, "id").end_rows();
                    ReadKind::Choices(add(sql))
                }
                NodeKind::Column(column) if is_selected => {
                    let kind = &column.column.kind;
                    let (alias, columns) = if column.in_locales {
                        ("loc", &mut plan.locale_columns)
                    } else {
                        (alias, &mut plan.columns)
                    };
                    columns.push(read_column(alias, &column.column));
                    let slot = columns.len() - 1;
                    ReadKind::Column(slot, kind)
                }
                NodeKind::Group(nodes) => {
                    let path = format!("{path}{}.", node.name);
                    ReadKind::Group(self.nodes(nodes, selection, alias, depth, &path, plan)?)
                }
                NodeKind::Join(join) if is_selected && depth == 0 => {
                    let path = format!("{path}{}", node.name);
                    let path = path.strip_prefix("version.").unwrap_or(&path);
                    let default = Default::default();
                    let query = match self.reading.joins {
                        Some(Joins::Disabled) => continue,
                        Some(Joins::Paths(paths)) => match paths.get(path) {
                            Some(None) => continue,
                            Some(Some(query)) => query,
                            None => &default,
                        },
                        None => &default,
                    };
                    let place = JoinPlace {
                        entity: self.entity,
                        alias,
                        path,
                        is_localized: node.is_localized,
                        reads_versions: self.reading.versions,
                        reads_drafts: self.reading.drafts,
                        locale: self.reading.locale,
                    };
                    let mut join = self.store.read_join(join, query, place, &self.aliases)?;
                    let slot = add(std::mem::take(&mut join.documents));
                    let count = join.count.take().map(add);
                    ReadKind::Join(slot, count, Box::new(join))
                }
                NodeKind::Numbers | NodeKind::Related { .. } | NodeKind::Texts => {
                    ReadKind::List(is_selected)
                }
                _ => continue,
            };
            read.push(ReadNode { node, kind });
        }
        Ok(read)
    }
}

fn read_column(alias: &str, column: &Column) -> Sql {
    let mut name = Sql::default();
    name.column(alias, &column.name);
    output(&column.kind, name)
}

pub(crate) fn returned(columns: &[(&ColumnKind, Sql)]) -> Sql {
    let columns = columns.iter();
    let columns = columns.map(|(kind, name)| output(kind, name.clone()));
    let mut sql = Sql::default();
    sql.array().append(Sql::joined(", ", columns)).push(")");
    sql
}

pub(crate) fn output(kind: &ColumnKind, mut name: Sql) -> Sql {
    match kind {
        ColumnKind::Geometry => {
            let mut sql = Sql::default();
            sql.either("ST_AsGeoJSON(", "json(").append(name);
            sql.push(")").either("::json", "");
            sql
        }
        ColumnKind::Timestamp => {
            name.either(" at time zone 'UTC'", "");
            name
        }
        ColumnKind::Numeric => {
            let mut sql = Sql::from("iif(typeof(");
            sql.append(name.clone())
                .push(") = 'real', format('%!.17g', ");
            sql.append(name.clone()).push("), ").append(name.clone());
            sql.push(")");
            let mut either = Sql::default();
            either.either(name, sql);
            either
        }
        kind if kind.is_vector() => {
            name.push("::text::json");
            name
        }
        _ => name,
    }
}

impl RowPlan<'_> {
    fn list(&self, alias: &str, table: &str) -> Sql {
        let mut sql = Sql::default();
        sql.rows();
        sql.append(row_of(&self.columns)).push(" order by ");
        sql.column(alias, "_order").push(") from ").table(table);
        sql.push(" ").push(alias);
        sql
    }

    fn data(&self, value: Value) -> RowData {
        let mut values = values_of(value, self.columns.len());
        values.resize(self.columns.len(), Value::Null);
        let locales = self.locales.map(|slot| {
            array(std::mem::take(&mut values[slot]))
                .into_iter()
                .filter_map(|row| {
                    let mut row = values_of(row, self.locale_columns.len());
                    row.resize(self.locale_columns.len(), Value::Null);
                    Some((text(std::mem::take(&mut row[0]))?, row))
                })
                .collect()
        });
        RowData {
            values,
            locales: locales.unwrap_or_default(),
        }
    }

    fn id(&self, row: &mut RowData) -> Value {
        match std::mem::take(&mut row.values[2]) {
            Value::Null => convert(&self.id_kind, std::mem::take(&mut row.values[0])),
            id => id,
        }
    }
}

struct RowData {
    values: Vec<Value>,
    locales: Vec<(String, Vec<Value>)>,
}

impl RowData {
    fn order(&self) -> i64 {
        self.values[1].as_i64().unwrap_or_default()
    }

    fn locale(&self) -> Option<&str> {
        self.values[3].as_str()
    }
}

struct BlockRow {
    index: usize,
    data: RowData,
}

type Items = HashMap<String, Vec<(Option<String>, Value)>>;

#[derive(Clone, Copy, Default)]
struct Place<'p> {
    path: &'p str,
    locale_row: Option<usize>,
    within: Option<&'p str>,
}

struct Reader<'p, 'a> {
    plan: &'p Plan<'a>,
    texts: Items,
    numbers: Items,
    relations: Items,
    blocks: HashMap<String, Vec<BlockRow>>,
}

fn take_matching<T>(
    items: &mut Vec<T>,
    within: Option<&str>,
    locale: impl Fn(&T) -> Option<&str>,
) -> Vec<T> {
    match within {
        None => std::mem::take(items),
        Some(_) => items
            .extract_if(.., |item| locale(item) == within)
            .collect(),
    }
}

fn group_by_locale(items: impl IntoIterator<Item = (Option<String>, Value)>) -> Document {
    let mut groups = Document::new();
    for (locale, value) in items {
        let Some(locale) = locale else { continue };
        let group = groups.entry(locale).or_insert_with(|| json!([]));
        if let Value::Array(group) = group {
            group.push(value);
        }
    }
    groups
}

impl Reader<'_, '_> {
    fn fields(
        &mut self,
        nodes: &[ReadNode<'_>],
        row: &mut RowData,
        place: Place<'_>,
        out: &mut Document,
    ) {
        for ReadNode { node, kind } in nodes {
            let path = format!("{}{}", place.path, node.name);
            let value = match kind {
                ReadKind::Array(slot, plan) => {
                    Some(self.array(node, plan, &mut row.values[*slot], &path, place))
                }
                ReadKind::Blocks => self.blocks(node, &path, place),
                ReadKind::Choices(slot) => {
                    let Value::Array(items) = &mut row.values[*slot] else {
                        out.insert(node.name.clone(), empty(node.is_localized));
                        continue;
                    };
                    let within = place.within.filter(|_| !node.is_localized);
                    let items = take_matching(items, within, |item| item[0].as_str());
                    let items = items.into_iter().filter_map(|item| {
                        let mut item = array(item).into_iter();
                        Some((text(item.next()?), item.next()?))
                    });
                    Some(if node.is_localized {
                        group_by_locale(items).into()
                    } else {
                        items.map(|(_, value)| value).collect()
                    })
                }
                ReadKind::Column(slot, kind) => self.column(node, *slot, kind, row, place),
                ReadKind::Group(nodes) => {
                    Some(self.group(node, nodes, row, &format!("{path}."), place))
                }
                ReadKind::Join(slot, count, join) => {
                    let mut read = |slot: usize| match place.within {
                        Some(_) => row.values[slot].clone(),
                        None => std::mem::take(&mut row.values[slot]),
                    };
                    let count = count.map(&mut read);
                    Some(join.value(read(*slot), count, self.plan.locales))
                }
                ReadKind::List(is_selected) => self.list(node, *is_selected, &path, place),
            };
            if let Some(value) = value {
                out.insert(node.name.clone(), value);
            }
        }
    }

    fn column(
        &self,
        node: &Node,
        slot: usize,
        kind: &ColumnKind,
        row: &mut RowData,
        place: Place<'_>,
    ) -> Option<Value> {
        if node.is_localized {
            let values = row.locales.iter_mut().map(|(locale, values)| {
                let value = convert(kind, std::mem::take(&mut values[slot]));
                (locale.clone(), value)
            });
            return Some(values.collect());
        }
        let is_in_locales = matches!(&node.kind, NodeKind::Column(column) if column.in_locales);
        let value = if is_in_locales {
            &mut row.locales.get_mut(place.locale_row?)?.1[slot]
        } else {
            &mut row.values[slot]
        };
        Some(convert(kind, std::mem::take(value)))
    }

    fn group(
        &mut self,
        node: &Node,
        nodes: &[ReadNode<'_>],
        row: &mut RowData,
        path: &str,
        place: Place<'_>,
    ) -> Value {
        if !node.is_localized {
            let mut group = Document::new();
            self.fields(nodes, row, Place { path, ..place }, &mut group);
            return group.into();
        }
        let stored: Vec<String> = row.locales.iter().map(|(code, _)| code.clone()).collect();
        let others = self
            .plan
            .locales
            .iter()
            .filter(|code| !stored.contains(code));
        let others: Vec<_> = others.map(|code| (code.clone(), None)).collect();
        let stored = stored.into_iter().enumerate();
        let locales = stored.map(|(index, code)| (code, Some(index)));
        let has_rows = !row.locales.is_empty();
        let groups = locales.chain(others).filter_map(|(locale, locale_row)| {
            let place = Place {
                path,
                locale_row,
                within: Some(&locale),
            };
            let mut group = Document::new();
            self.fields(nodes, row, place, &mut group);
            (locale_row.is_some() || !has_rows || is_stored(nodes, &group))
                .then(|| (locale, Value::Object(group)))
        });
        groups.collect()
    }

    fn array(
        &mut self,
        node: &Node,
        plan: &RowPlan<'_>,
        value: &mut Value,
        path: &str,
        place: Place<'_>,
    ) -> Value {
        let Value::Array(rows) = value else {
            return empty(node.is_localized);
        };
        let within = place.within.filter(|_| !node.is_localized);
        let rows = take_matching(rows, within, |row| {
            let first = if plan.columns.len() > MAX_ARGUMENTS {
                &row[0][3]
            } else {
                &row[3]
            };
            first.as_str()
        });
        let rows = rows.into_iter().enumerate().map(|(index, value)| {
            let row = plan.data(value);
            self.row(node, plan, row, index, path, place, None)
        });
        if node.is_localized {
            group_by_locale(rows).into()
        } else {
            rows.map(|(_, row)| row).collect()
        }
    }

    fn blocks(&mut self, node: &Node, path: &str, place: Place<'_>) -> Option<Value> {
        let within = place.within.filter(|_| !node.is_localized);
        let rows = take_matching(self.blocks.get_mut(path)?, within, |row| row.data.locale());
        let plan = self.plan;
        let NodeKind::Blocks(blocks) = &node.kind else {
            return None;
        };
        let rows = rows.into_iter().enumerate().map(|(index, row)| {
            let (_, table, plan) = &plan.blocks[row.index];
            let block = blocks.iter().find(|block| block.rows.table == *table);
            let block_type = block.map(|block| block.slug.as_str());
            self.row(node, plan, row.data, index, path, place, block_type)
        });
        Some(if node.is_localized {
            group_by_locale(rows).into()
        } else {
            rows.map(|(_, row)| row).collect()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        node: &Node,
        plan: &RowPlan<'_>,
        mut row: RowData,
        index: usize,
        path: &str,
        place: Place<'_>,
        block_type: Option<&str>,
    ) -> (Option<String>, Value) {
        let locale = text(std::mem::take(&mut row.values[3]));
        let index = if node.is_localized {
            row.order() - 1
        } else {
            index as i64
        };
        let mut document = Document::new();
        document.insert("id".into(), plan.id(&mut row));
        if let Some(block_type) = block_type {
            document.insert("blockType".into(), block_type.into());
        }
        let within = if node.is_localized {
            locale.as_deref()
        } else {
            place.within
        };
        let place = Place {
            path: &format!("{path}.{index}."),
            locale_row: None,
            within,
        };
        self.fields(&plan.nodes, &mut row, place, &mut document);
        (locale, document.into())
    }

    fn list(
        &mut self,
        node: &Node,
        is_selected: bool,
        path: &str,
        place: Place<'_>,
    ) -> Option<Value> {
        let (items, to, has_many) = match &node.kind {
            NodeKind::Numbers => (&mut self.numbers, None, true),
            NodeKind::Related { to, has_many, .. } => (&mut self.relations, to.as_ref(), *has_many),
            _ => (&mut self.texts, None, true),
        };
        let within = place.within.filter(|_| !node.is_localized);
        let items = items.get_mut(path).filter(|_| is_selected);
        let Some(items) = items else {
            if !has_many {
                return None;
            }
            let locales = match &node.kind {
                _ if !node.is_localized => return Some(json!([])),
                NodeKind::Related { .. } => std::slice::from_ref(self.plan.default_locale),
                _ => self.plan.locales,
            };
            let locales = locales.iter().map(|locale| (locale.clone(), json!([])));
            return Some(locales.collect());
        };
        let items = take_matching(items, within, |(locale, _)| locale.as_deref());
        let is_number = matches!(node.kind, NodeKind::Numbers);
        let items = items.into_iter().map(|(locale, mut value)| {
            if is_number {
                value = number(value);
            } else if to.is_some() {
                value = std::mem::take(&mut value["value"]);
            }
            (locale, value)
        });
        if has_many {
            return Some(if node.is_localized {
                group_by_locale(items).into()
            } else {
                items.map(|(_, value)| value).collect()
            });
        }
        if node.is_localized {
            let mut related = Document::new();
            for (locale, value) in items {
                if let Some(locale) = locale {
                    related.entry(locale).or_insert(value);
                }
            }
            return Some(related.into());
        }
        items.map(|(_, value)| value).next()
    }
}

fn is_stored(nodes: &[ReadNode<'_>], values: &Document) -> bool {
    nodes.iter().any(|ReadNode { node, kind }| {
        let Some(value) = values.get(&node.name) else {
            return false;
        };
        match (kind, value) {
            (ReadKind::Join(..), _) => false,
            (ReadKind::Group(nodes), Value::Object(group)) if !node.is_localized => {
                is_stored(nodes, group)
            }
            _ => has_content(value),
        }
    })
}

fn has_content(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => fields.values().any(has_content),
        _ => true,
    }
}

fn empty(is_localized: bool) -> Value {
    if is_localized { json!({}) } else { json!([]) }
}
