use std::cell::Cell;

use cargohold_contracts::{
    Clause, Condition, Document, Error, Operator, Relation, Result, Sort, Value, Where,
};
use http::StatusCode;

use crate::{
    compare::{Rules, Target, compare, is_comparable, is_nothing, is_true, joined, list, near},
    layout::{BlockNode, Entity, JoinNode, Node, NodeKind, Rows, Stored},
    schema::{ColumnKind, Dialect},
    sql::Sql,
    sqlite::matches_rows,
    store::Store,
};

const ANY_ROW: char = '\0';

#[derive(Clone, Debug)]
pub(crate) struct Join {
    key: String,
    table: String,
    alias: String,
    parent: String,
    link: Sql,
    filter: Option<Sql>,
    is_rows: bool,
    is_many: bool,
    locale: Option<String>,
}

impl Join {
    fn condition(&self) -> Sql {
        let mut sql = self.link.clone();
        if let Some(filter) = &self.filter {
            sql.push(" and ").append(filter.clone());
        }
        sql
    }

    fn source(&self) -> Sql {
        let mut sql = Sql::default();
        sql.table(&self.table).push(" ").push(&self.alias);
        sql
    }
}

#[derive(Clone, Debug)]
pub(crate) struct At<'a> {
    pub entity: &'a Entity,
    pub doc: String,
    rows: &'a Rows,
    row: String,
    nodes: &'a [Node],
    storage: String,
    key: String,
    locale: Option<String>,
    is_localized: bool,
    blocks: Vec<usize>,
}

impl<'a> At<'a> {
    pub fn new(entity: &'a Entity, alias: &str, locale: Option<&str>) -> Self {
        Self {
            entity,
            doc: alias.into(),
            rows: &entity.rows,
            row: alias.into(),
            nodes: &entity.rows.fields,
            storage: String::new(),
            key: alias.into(),
            locale: locale.filter(|&locale| locale != "all").map(Into::into),
            is_localized: false,
            blocks: Vec::new(),
        }
    }

    fn row_locale(&self) -> Option<String> {
        self.locale.clone().filter(|_| self.is_localized)
    }
}

#[derive(Debug)]
pub(crate) struct Order {
    pub value: Sql,
    pub descending: bool,
    pub is_own: bool,
}

#[derive(Debug)]
pub(crate) struct Filter {
    table: String,
    alias: String,
    joins: Vec<Join>,
    pub condition: Option<Sql>,
    order: Vec<Order>,
    has_sort: bool,
    has_unused_joins: bool,
}

impl Filter {
    pub fn is_many(&self) -> bool {
        self.joins.iter().any(|join| join.is_many)
    }

    pub fn has_joins(&self) -> bool {
        !self.joins.is_empty()
    }

    pub fn reads_other_tables(&self) -> bool {
        self.has_joins() || self.has_unused_joins
    }

    pub fn and(&mut self, condition: Sql) {
        self.condition = Some(match self.condition.take() {
            Some(own) => {
                let mut both = Sql::from("(");
                both.append(own).push(") and ").append(condition);
                both
            }
            None => condition,
        });
    }

    pub fn locale(&self) -> Option<Sql> {
        let join = self.joins.iter().find(|join| join.locale.is_some())?;
        let mut sql = Sql::default();
        sql.push(&join.alias).push(".").name(join.locale.as_ref()?);
        Some(sql)
    }

    pub fn source(&self) -> Sql {
        let mut sql = Sql::from(" from ");
        sql.table(&self.table).push(" as ").push(&self.alias);
        for join in &self.joins {
            sql.push(" left join ").append(join.source());
            sql.push(" on ").append(join.condition());
        }
        if let Some(condition) = &self.condition {
            sql.push(" where ").append(condition.clone());
        }
        sql
    }

    fn order(&self) -> Vec<Sql> {
        let is_many = self.is_many();
        let order = self.order.iter().map(|order| {
            if order.is_own || !is_many {
                return order.value.clone();
            }
            largest(&order.value, order.descending)
        });
        order.collect()
    }

    fn group(&self) -> Sql {
        let mut sql = Sql::default();
        if self.is_many() {
            sql.push(" group by ").push(&self.alias).push(".\"id\"");
        }
        sql
    }

    fn ordered(&self, values: impl IntoIterator<Item = Sql>) -> Sql {
        let mut sql = Sql::default();
        for (index, (order, value)) in self.order.iter().zip(values).enumerate() {
            sql.push(if index == 0 { " order by " } else { ", " });
            sql.append(value);
            if order.descending {
                sql.push(" desc");
            }
        }
        sql
    }

    pub fn ids(&self, value: &Sql, group: Option<&Sql>, limits: &Limits) -> Sql {
        let mut sql = Sql::from("select ");
        sql.append(value.clone()).append(self.source());
        sql.append(self.group());
        if let Some(group) = group.filter(|_| self.is_many()) {
            sql.push(", ").append(group.clone());
        }
        sql.append(self.ordered(self.order()));
        sql.append(limits.sql());
        sql
    }

    pub fn unordered_ids(&self, value: &Sql) -> Sql {
        let mut sql = Sql::from("select ");
        sql.append(value.clone()).append(self.source());
        sql.append(self.group());
        sql
    }

    pub fn sort_value(&self) -> Sql {
        let has_sort = self.has_sort;
        let value = self.order().into_iter().next().filter(|_| has_sort);
        value.unwrap_or_else(|| "null".into())
    }

    pub fn largest_first(&self) -> Sql {
        let mut sql = Sql::default();
        for order in self.order.iter().take(1) {
            sql.push(" order by ").append(largest(&order.value, true));
            sql.push(if order.descending { " desc" } else { "" });
        }
        sql
    }

    pub fn documents(&self, document: Sql, limits: &Limits) -> Sql {
        let mut sql = Sql::from("select ");
        sql.append(document);
        if !self.is_many() && limits.offset == 0 {
            sql.append(self.source()).append(self.ordered(self.order()));
            sql.append(limits.sql());
            return sql;
        }
        sql.push(" from (select ").push(&self.alias).push(".\"id\"");
        for (index, value) in self.order().into_iter().enumerate() {
            sql.push(", ").append(value).push(&format!(" as s{index}"));
        }
        sql.append(self.source()).append(self.group());
        sql.append(self.ordered(self.order())).append(limits.sql());
        sql.push(") page join ").table(&self.table);
        sql.push(" as ").push(&self.alias).push(" on ");
        sql.push(&self.alias).push(".\"id\" = page.\"id\"");
        let names = (0..).map(|index| Sql::from(format!("page.s{index}").as_str()));
        sql.append(self.ordered(names));
        sql
    }

    pub fn count(&self) -> Sql {
        let mut sql = Sql::from("select count(");
        if self.is_many() {
            sql.push("distinct ").push(&self.alias).push(".\"id\"");
        } else {
            sql.push("*");
        }
        sql.push(")").either("::int8::text::json", "");
        sql.append(self.source());
        sql
    }
}

fn largest(value: &Sql, descending: bool) -> Sql {
    let mut largest = Sql::from(if descending { "max(" } else { "min(" });
    largest.append(value.clone()).push(")");
    let mut sql = Sql::from("(array_agg(");
    sql.append(value.clone()).push(" order by ");
    sql.append(value.clone());
    sql.push(if descending { " desc" } else { "" });
    sql.push(") filter (where ").append(value.clone());
    sql.push(" is not null))[1]");
    let mut either = Sql::default();
    either.either(sql, largest);
    either
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Limits {
    pub limit: Option<i64>,
    pub offset: i64,
}

impl Limits {
    pub fn sql(&self) -> Sql {
        let mut sql = Sql::default();
        if let Some(limit) = self.limit {
            sql.push(&format!(" limit {limit}"));
        }
        if self.offset > 0 {
            if self.limit.is_none() {
                sql.either("", " limit -1");
            }
            sql.push(&format!(" offset {}", self.offset));
        }
        sql
    }
}

enum Step<'a> {
    Found(Target),
    Entered(At<'a>, bool),
}

pub(crate) struct Builder<'a> {
    store: &'a Store,
    aliases: &'a Cell<usize>,
    joins: Vec<Join>,
    near: Option<Sql>,
    shared_by: Option<String>,
    has_sort: bool,
    has_unused_joins: bool,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

fn negated(condition: Sql) -> Sql {
    let mut sql = Sql::from("not ");
    sql.append(condition);
    sql
}

fn stored_at(alias: &str, column: &str, storage: &str) -> Sql {
    let mut sql = Sql::default();
    sql.push(alias).push(".").name(column);
    if storage.contains(ANY_ROW) {
        let mut pattern = String::from("^");
        for character in storage.chars() {
            if character == ANY_ROW {
                pattern.push_str("[0-9]+");
                continue;
            }
            if character.is_ascii_punctuation() && character != '_' {
                pattern.push('\\');
            }
            pattern.push(character);
        }
        let glob = matches_rows(sql.clone(), storage, ANY_ROW);
        sql.push(" ~ ").bind(Some(pattern + "$"));
        let mut either = Sql::default();
        either.either(sql, glob);
        return either;
    } else {
        sql.push(" = ").bind(Some(storage.into()));
    }
    sql
}

fn rows_exist(joins: &[Join], condition: Option<Sql>) -> Option<Sql> {
    let (first, nested) = joins.split_first()?;
    let mut sql = Sql::from("exists (select 1 from ");
    sql.append(first.source());
    for join in nested {
        let kind = if join.is_rows {
            " join "
        } else {
            " left join "
        };
        sql.push(kind).append(join.source());
        sql.push(" on ").append(join.condition());
    }
    sql.push(" where ").append(first.condition());
    if let Some(condition) = condition {
        sql.push(" and ").append(condition);
    }
    sql.push(")");
    Some(sql)
}

pub(crate) fn segments(path: &str) -> Vec<String> {
    path.replace("__", ".").split('.').map(Into::into).collect()
}

impl<'a> Builder<'a> {
    pub fn new(store: &'a Store, aliases: &'a Cell<usize>) -> Self {
        Self {
            store,
            aliases,
            joins: Vec::new(),
            near: None,
            shared_by: None,
            has_sort: false,
            has_unused_joins: false,
        }
    }

    fn nested(&self) -> Self {
        Self::new(self.store, self.aliases)
    }

    pub fn alias(&self) -> String {
        let number = self.aliases.get() + 1;
        self.aliases.set(number);
        format!("t{number}")
    }

    pub fn share(&mut self, slug: &str) {
        self.shared_by = Some(slug.into());
    }

    pub fn finish(self, at: &At<'_>, condition: Option<Sql>, order: Vec<Order>) -> Filter {
        Filter {
            table: at.entity.rows.table.clone(),
            alias: at.doc.clone(),
            joins: self.joins,
            condition,
            order,
            has_sort: self.has_sort,
            has_unused_joins: self.has_unused_joins,
        }
    }

    fn join(
        &mut self,
        key: String,
        table: &str,
        is_rows: bool,
        link: impl Fn(&str) -> Sql,
    ) -> usize {
        if let Some(index) = self.joins.iter().position(|join| join.key == key) {
            return index;
        }
        let alias = self.alias();
        self.joins.push(Join {
            key,
            table: table.into(),
            parent: String::new(),
            link: link(&alias),
            filter: None,
            alias,
            is_rows,
            is_many: is_rows,
            locale: None,
        });
        self.joins.len() - 1
    }

    fn join_children(
        &mut self,
        key: String,
        table: &str,
        columns: [&str; 2],
        parent: &str,
        locale: Option<&str>,
        path: Option<Sql>,
    ) -> String {
        let [parent_column, locale_column] = columns;
        let is_known = self.joins.iter().any(|join| join.key == key);
        let index = self.join(key, table, true, |alias| {
            let mut sql = Sql::default();
            sql.push(alias).push(".").name(parent_column);
            sql.push(" = ").push(parent).push(".\"id\"");
            sql
        });
        let has_locale = self
            .store
            .schema
            .table(table)
            .is_some_and(|table| table.columns.contains_key(locale_column));
        let join = &mut self.joins[index];
        if !is_known {
            let mut filters: Vec<Sql> = path.into_iter().collect();
            if let Some(locale) = locale.filter(|_| has_locale) {
                let mut sql = Sql::default();
                sql.push(&join.alias).push(".").name(locale_column);
                sql.push(" = ").bind(Some(locale.into()));
                filters.push(sql);
            }
            join.parent = parent.into();
            join.locale = has_locale.then(|| locale_column.into());
            if !filters.is_empty() {
                join.filter = Some(Sql::joined(" and ", filters));
            }
        }
        join.alias.clone()
    }

    fn join_locales(&mut self, at: &At<'_>) -> Result<String> {
        let table = at
            .rows
            .locales
            .as_ref()
            .ok_or_else(|| Error::internal(format!("{} has no locales.", at.rows.table)))?;
        let locale = at.locale.as_deref();
        let key = format!("{} locales {}", at.row, locale.unwrap_or("all"));
        let columns = ["_parent_id", "_locale"];
        let alias = self.join_children(key, table, columns, &at.row, locale, None);
        if let Some(join) = self.joins.iter_mut().find(|join| join.alias == alias) {
            join.is_rows = false;
            join.is_many = locale.is_none();
        }
        Ok(alias)
    }

    fn join_related(&mut self, at: &At<'a>, slug: &str, key: String, id: &Sql) -> Result<At<'a>> {
        let entity = self.store.collection(slug)?;
        let index = self.join(key.clone(), &entity.rows.table, false, |alias| {
            let mut sql = Sql::default();
            sql.push(alias).push(".\"id\" = ").append(id.clone());
            sql
        });
        let alias = self.joins[index].alias.clone();
        Ok(At {
            key,
            ..At::new(entity, &alias, at.locale.as_deref())
        })
    }

    fn step(&mut self, at: At<'a>, path: &[String], value: &Value) -> Result<(Step<'a>, usize)> {
        let mut at = at;
        let mut used = 0;
        loop {
            let name = path.get(used).map(String::as_str).unwrap_or_default();
            let node = at.nodes.iter().find(|node| node.name == name);
            let Some(node) = node else {
                let is_row = at.storage.ends_with(&format!("{ANY_ROW}."));
                if name == "_order" && is_row {
                    let mut column = Sql::default();
                    column.push(&at.row).push(".\"_order\"");
                    let target = Target::Column {
                        field: None,
                        column,
                        kind: ColumnKind::Integer,
                        stored: Stored::Number,
                        has_many: false,
                        json_path: Vec::new(),
                    };
                    return Ok((Step::Found(target), path.len()));
                }
                if name == "id" && (is_row || at.storage.is_empty()) {
                    let mut column = Sql::default();
                    column.push(&at.row).push(".\"id\"");
                    let kind = at.rows.id_kind(&self.store.schema).clone();
                    let target = Target::Column {
                        field: Some(self.store.id_field()),
                        stored: match kind {
                            ColumnKind::Integer | ColumnKind::Numeric | ColumnKind::Serial => {
                                Stored::Number
                            }
                            _ => Stored::Text,
                        },
                        kind,
                        column,
                        has_many: false,
                        json_path: Vec::new(),
                    };
                    return Ok((Step::Found(target), path.len()));
                }
                return Err(invalid(format!("Cannot find field for path at {name}")));
            };
            used += 1;
            at.key = format!("{}.{name}", at.key);
            at.is_localized |= node.is_localized;
            if node.is_localized
                && let Some(locale) = path.get(used)
                && self.store.schema.locales.contains(locale)
            {
                at.locale = Some(locale.clone());
                at.key = format!("{}.{locale}", at.key);
                used += 1;
            }
            let rest = &path[used..];
            let locale = at.row_locale();
            let locale = locale.as_deref();
            let storage = format!("{}{name}", at.storage);
            let is_value = match &node.kind {
                NodeKind::Column(column) => !matches!(
                    column.stored,
                    Stored::Json | Stored::RichText | Stored::Related(_)
                ),
                NodeKind::Texts | NodeKind::Numbers | NodeKind::Choices(_) => true,
                _ => false,
            };
            if let Some(name) = rest.first().filter(|_| is_value)
                && at.storage.contains(ANY_ROW)
            {
                return Err(invalid(format!("Cannot find field for path at {name}")));
            }
            match &node.kind {
                NodeKind::Group(nodes) => {
                    at.nodes = nodes;
                    at.storage = format!("{storage}.");
                }
                NodeKind::Array(rows) => {
                    let columns = ["_parent_id", "_locale"];
                    let key = at.key.clone();
                    at.row = self.join_children(key, &rows.table, columns, &at.row, locale, None);
                    at.rows = rows;
                    at.nodes = &rows.fields;
                    at.storage = format!("{storage}.{ANY_ROW}.");
                }
                NodeKind::Blocks(blocks) => {
                    if rest.first().is_some_and(|segment| segment == "blockType") {
                        let target = self.block_types(&at, blocks, &storage, value)?;
                        return Ok((Step::Found(target), path.len()));
                    }
                    return self.block(&at, blocks, &storage, path, used, value);
                }
                NodeKind::Join(join) => {
                    let related = self.join_documents(&at, join)?;
                    return Ok((Step::Entered(related, true), used));
                }
                NodeKind::Texts | NodeKind::Numbers => {
                    let is_text = matches!(node.kind, NodeKind::Texts);
                    let (table, column) = if is_text {
                        (&at.entity.texts, "text")
                    } else {
                        (&at.entity.numbers, "number")
                    };
                    let table = table
                        .as_ref()
                        .ok_or_else(|| Error::internal(format!("No table stores {storage}.")))?;
                    let alias = self.join_items(&at, table, &storage, locale);
                    let mut sql = Sql::default();
                    sql.push(&alias).push(".").name(column);
                    let target = Target::Column {
                        field: node.field.clone(),
                        column: sql,
                        kind: if is_text {
                            ColumnKind::Varchar
                        } else {
                            ColumnKind::Numeric
                        },
                        stored: if is_text {
                            Stored::Text
                        } else {
                            Stored::Number
                        },
                        has_many: true,
                        json_path: Vec::new(),
                    };
                    return Ok((Step::Found(target), path.len()));
                }
                NodeKind::Choices(table) => {
                    let columns = ["parent_id", "locale"];
                    let key = at.key.clone();
                    let alias = self.join_children(key, table, columns, &at.row, locale, None);
                    let table = self.store.schema.table(table);
                    let kind = table.and_then(|table| table.columns.get("value"));
                    let mut column = Sql::default();
                    column.push(&alias).push(".\"value\"");
                    let target = Target::Column {
                        field: node.field.clone(),
                        column,
                        kind: kind.map_or(ColumnKind::Varchar, |column| column.kind.clone()),
                        stored: Stored::Choice,
                        has_many: true,
                        json_path: Vec::new(),
                    };
                    return Ok((Step::Found(target), path.len()));
                }
                NodeKind::Related { to, targets, .. } => {
                    let relations =
                        at.entity.relations.as_ref().ok_or_else(|| {
                            Error::internal(format!("No table stores {storage}."))
                        })?;
                    let alias = self.join_items(&at, &relations.table, &storage, locale);
                    let id = |column: &str| {
                        let mut sql = Sql::default();
                        sql.push(&alias).push(".").name(column);
                        sql
                    };
                    let Some(to) = to else {
                        let columns = targets.iter().filter_map(|slug| {
                            let column = relations.targets.get(slug)?;
                            Some((slug.clone(), id(&column.name), column.kind.clone()))
                        });
                        let columns = columns.collect();
                        let target = match rest.first().map(String::as_str) {
                            Some("relationTo") => Target::RelationTo(columns),
                            None | Some("value") => Target::Related(columns),
                            Some(_) => return Err(invalid("Not supported")),
                        };
                        return Ok((Step::Found(target), path.len()));
                    };
                    let column = relations.targets.get(to).ok_or_else(|| {
                        Error::internal(format!("{} cannot point to {to}.", relations.table))
                    })?;
                    if rest.is_empty() || rest == ["id"] {
                        let target = Target::Column {
                            field: node.field.clone(),
                            column: id(&column.name),
                            kind: column.kind.clone(),
                            stored: Stored::Related(to.clone()),
                            has_many: true,
                            json_path: Vec::new(),
                        };
                        return Ok((Step::Found(target), path.len()));
                    }
                    let key = format!("{} document", at.key);
                    let related = self.join_related(&at, to, key, &id(&column.name))?;
                    return Ok((Step::Entered(related, false), used));
                }
                NodeKind::Column(column) => {
                    let alias = if column.in_locales {
                        self.join_locales(&at)?
                    } else {
                        at.row.clone()
                    };
                    let mut sql = Sql::default();
                    sql.push(&alias).push(".").name(&column.column.name);
                    if let Stored::Related(to) = &column.stored
                        && !rest.is_empty()
                        && rest != ["id"]
                    {
                        let key = format!("{} document", at.key);
                        let related = self.join_related(&at, to, key, &sql)?;
                        return Ok((Step::Entered(related, false), used));
                    }
                    let is_json = matches!(column.stored, Stored::Json | Stored::RichText);
                    let target = Target::Column {
                        field: node.field.clone(),
                        column: sql,
                        kind: column.column.kind.clone(),
                        stored: column.stored.clone(),
                        has_many: false,
                        json_path: if is_json { rest.to_vec() } else { Vec::new() },
                    };
                    return Ok((Step::Found(target), path.len()));
                }
            }
        }
    }

    fn join_items(
        &mut self,
        at: &At<'_>,
        table: &str,
        storage: &str,
        locale: Option<&str>,
    ) -> String {
        let key = at.key.clone();
        let is_known = self.joins.iter().any(|join| join.key == key);
        let columns = ["parent_id", "locale"];
        let alias = self.join_children(key, table, columns, &at.doc, locale, None);
        if !is_known && let Some(join) = self.joins.last_mut() {
            let mut filter = stored_at(&alias, "path", storage);
            if let Some(locale) = join.filter.take() {
                filter.push(" and ").append(locale);
            }
            join.filter = Some(filter);
        }
        alias
    }

    fn join_block(
        &mut self,
        at: &At<'_>,
        block: &BlockNode,
        storage: &str,
        locale: Option<&str>,
    ) -> String {
        let key = format!("{} {}", at.key, block.slug);
        let is_known = self.joins.iter().any(|join| join.key == key);
        let columns = ["_parent_id", "_locale"];
        let alias = self.join_children(key, &block.rows.table, columns, &at.doc, locale, None);
        if !is_known && let Some(join) = self.joins.last_mut() {
            let mut filter = stored_at(&alias, "_path", storage);
            if let Some(locale) = join.filter.take() {
                filter.push(" and ").append(locale);
            }
            join.filter = Some(filter);
        }
        alias
    }

    fn block_types(
        &mut self,
        at: &At<'_>,
        blocks: &[BlockNode],
        storage: &str,
        value: &Value,
    ) -> Result<Target> {
        let block = blocks
            .iter()
            .find(|block| value.as_str() == Some(&block.slug))
            .ok_or_else(|| invalid("Block was not found"))?;
        let locale = at.row_locale();
        let alias = self.join_block(at, block, storage, locale.as_deref());
        let mut column = Sql::default();
        column.push(&alias).push(".\"id\"");
        let column = (block.slug.clone(), column, ColumnKind::Integer);
        Ok(Target::RelationTo(vec![column]))
    }

    fn block(
        &mut self,
        at: &At<'a>,
        blocks: &'a [BlockNode],
        storage: &str,
        path: &[String],
        used: usize,
        value: &Value,
    ) -> Result<(Step<'a>, usize)> {
        let chosen = at.blocks.first();
        for (index, block) in blocks.iter().enumerate() {
            if chosen.is_some_and(|&chosen| chosen != index) {
                continue;
            }
            let known = self.joins.len();
            let locale = at.row_locale();
            let row = self.join_block(at, block, storage, locale.as_deref());
            let nested = At {
                rows: &block.rows,
                row,
                nodes: &block.rows.fields,
                storage: format!("{storage}.{ANY_ROW}."),
                key: format!("{} {}", at.key, block.slug),
                blocks: at.blocks.iter().skip(1).copied().collect(),
                ..at.clone()
            };
            match self.step(nested, &path[used..], value) {
                Ok((step, taken)) => return Ok((step, used + taken)),
                Err(_) => self.joins.truncate(known),
            }
        }
        let name = path.get(used).map(String::as_str).unwrap_or_default();
        Err(invalid(format!("Cannot find field for path at {name}")))
    }

    fn join_documents(&mut self, at: &At<'a>, join: &JoinNode) -> Result<At<'a>> {
        let Relation::One(slug) = &join.collection else {
            return Err(invalid("Not supported"));
        };
        let entity = self.store.collection(slug)?;
        let key = format!("{} documents", at.key);
        let related = |alias: &str| At {
            key: key.clone(),
            ..At::new(entity, alias, at.locale.as_deref())
        };
        if let Some(known) = self.joins.iter().find(|join| join.key == key) {
            return Ok(related(&known.alias));
        }
        let document = self.alias();
        let mut on = self.nested();
        let path = segments(&join.on);
        let (step, _) = on.step(related(&document), &path, &Value::Null)?;
        let Step::Found(Target::Column { mut column, .. }) = step else {
            return Err(invalid("Not supported"));
        };
        column.push(" = ").push(&at.doc).push(".\"id\"");
        let start = on.joins.iter().rposition(|join| join.parent == document);
        on.joins.drain(..start.unwrap_or(0));
        let count = on.joins.len();
        let mut link = column;
        for (index, mut join) in on.joins.into_iter().rev().enumerate() {
            let previous = std::mem::replace(&mut link, join.link);
            join.link = previous;
            join.key = format!("{key} {}", count - index);
            join.is_rows = index == 0;
            join.is_many = index == 0;
            self.joins.push(join);
        }
        self.joins.push(Join {
            key: key.clone(),
            table: entity.rows.table.clone(),
            alias: document.clone(),
            parent: String::new(),
            link,
            filter: None,
            is_rows: count == 0,
            is_many: count == 0,
            locale: None,
        });
        Ok(related(&document))
    }

    pub fn resolve(
        &mut self,
        at: &At<'a>,
        path: &[String],
        value: &Value,
    ) -> Result<(Target, bool)> {
        let mut at = at.clone();
        let mut path = path;
        let mut has_crossed = false;
        loop {
            let (step, used) = self.step(at, path, value)?;
            match step {
                Step::Found(target) => {
                    let is_related = matches!(
                        target,
                        Target::Column {
                            stored: Stored::Related(_),
                            ..
                        }
                    );
                    has_crossed |= is_related && path.last().is_some_and(|name| name == "id");
                    return Ok((target, has_crossed));
                }
                Step::Entered(related, _) => {
                    has_crossed = true;
                    at = related;
                    path = &path[used..];
                }
            }
        }
    }

    fn block_count(&self, nodes: &[Node], path: &[String], chosen: &[usize]) -> usize {
        let Some((name, rest)) = path.split_first() else {
            return 0;
        };
        let Some(node) = nodes.iter().find(|node| &node.name == name) else {
            return 0;
        };
        let locales = &self.store.schema.locales;
        let has_locale =
            node.is_localized && rest.first().is_some_and(|name| locales.contains(name));
        let rest = &rest[usize::from(has_locale)..];
        match &node.kind {
            NodeKind::Group(nodes) => self.block_count(nodes, rest, chosen),
            NodeKind::Array(rows) => self.block_count(&rows.fields, rest, chosen),
            NodeKind::Blocks(blocks) => match chosen.split_first() {
                Some((&index, chosen)) => {
                    self.block_count(&blocks[index].rows.fields, rest, chosen)
                }
                None if rest.first().is_some_and(|name| name == "blockType") => 0,
                None => blocks.len(),
            },
            _ => 0,
        }
    }

    fn block_choices(&self, at: &At<'a>, path: &[String], value: &Value) -> Vec<At<'a>> {
        let count = self.block_count(at.nodes, path, &at.blocks);
        let choices = (0..count).flat_map(|index| {
            let mut at = at.clone();
            at.blocks.push(index);
            if self.nested().resolve(&at, path, value).is_err() {
                return Vec::new();
            }
            let choices = self.block_choices(&at, path, value);
            if choices.is_empty() {
                vec![at]
            } else {
                choices
            }
        });
        choices.collect()
    }

    fn in_any_block(
        &self,
        choices: &[At<'a>],
        path: &[String],
        operator: Operator,
        value: &Value,
        rules: Rules<'_>,
    ) -> Result<Option<Sql>> {
        let (operator, value, is_negated) = match operator {
            Operator::Exists if !is_true(value) => (operator, &Value::Bool(true), true),
            Operator::NotEquals if !is_nothing(value) => (Operator::Equals, value, true),
            Operator::NotIn => (Operator::In, value, true),
            Operator::NotLike => (Operator::Like, value, true),
            _ => (operator, value, false),
        };
        let mut conditions = Vec::new();
        for at in choices {
            let mut rows = self.nested();
            let (target, _) = rows.resolve(at, path, value)?;
            if let Some(condition) = compare(&target, operator, value, rules)? {
                conditions.extend(rows_exist(&rows.joins, Some(condition)));
            }
        }
        let condition = joined(" or ", conditions);
        Ok(if is_negated {
            condition.map(negated)
        } else {
            condition
        })
    }

    pub fn filter(&mut self, at: &At<'a>, filter: &Where) -> Result<Option<Sql>> {
        let mut conditions = Vec::new();
        for clause in &filter.0 {
            match clause {
                Clause::And(filters) | Clause::Or(filters) => {
                    let mut group = Vec::new();
                    for filter in filters {
                        group.extend(self.filter(at, filter)?);
                    }
                    let separator = if matches!(clause, Clause::Or(_)) {
                        " or "
                    } else {
                        " and "
                    };
                    conditions.extend(joined(separator, group));
                }
                Clause::Field(condition) => {
                    for (operator, value) in &condition.operators {
                        conditions.extend(self.condition(at, condition, *operator, value)?);
                    }
                }
                Clause::Invalid(_) => {}
            }
        }
        Ok(joined(" and ", conditions))
    }

    fn condition(
        &mut self,
        at: &At<'a>,
        condition: &Condition,
        operator: Operator,
        value: &Value,
    ) -> Result<Option<Sql>> {
        let path = segments(&condition.path);
        let locale = at.locale.clone();
        let rules = Rules {
            handlers: &self.store.handlers,
            locale: locale.as_deref(),
            path: &condition.path,
            dialect: self.store.schema.options.dialect,
        };
        if operator == Operator::Exists
            && let Some((name, blocks)) = path.split_last()
            && name == "blockType"
            && self.nested().resolve(at, &path, &Value::Null).is_err()
        {
            let path = [blocks, &["id".into()]].concat();
            let choices = self.block_choices(at, &path, value);
            if !choices.is_empty() {
                self.has_unused_joins = true;
                return self.in_any_block(&choices, &path, operator, value, rules);
            }
        }
        if !value.is_object() && !matches!(operator, Operator::All | Operator::Near) {
            let choices = self.block_choices(at, &path, value);
            if choices.len() > 1 {
                self.has_unused_joins |= !matches!(
                    operator,
                    Operator::NotEquals | Operator::NotIn | Operator::NotLike
                );
                return self.in_any_block(&choices, &path, operator, value, rules);
            }
        }
        if let Some(slug) = self.shared_by.clone() {
            let text = |column: Sql| Target::Column {
                field: None,
                column,
                kind: ColumnKind::Text,
                stored: Stored::Text,
                has_many: false,
                json_path: Vec::new(),
            };
            let target = match path.as_slice() {
                [name] | [_, name] if name == "relationTo" => {
                    let mut name = Sql::default();
                    name.bind(Some(slug)).either("::text", "");
                    Some(text(name))
                }
                _ if self.nested().resolve(at, &path, value).is_err() => {
                    let mut nothing = Sql::from("null");
                    nothing.either("::text", "");
                    Some(text(nothing))
                }
                _ => None,
            };
            if let Some(target) = target {
                return compare(&target, operator, value, rules);
            }
            let mut rows = self.nested();
            let (target, _) = rows.resolve(at, &path, value)?;
            if rows.joins.iter().any(|join| join.is_rows) {
                let is_missing = operator == Operator::Exists && !is_true(value);
                let value = if is_missing {
                    &Value::Bool(true)
                } else {
                    value
                };
                let matching = compare(&target, operator, value, rules)?;
                let matching = matching.and_then(|sql| rows_exist(&rows.joins, Some(sql)));
                return Ok(if is_missing {
                    matching.map(negated)
                } else {
                    matching
                });
            }
        }
        if let Value::Array(slugs) = value
            && let Operator::In | Operator::NotIn = operator
            && path.last().is_some_and(|name| name == "blockType")
        {
            let (operator, separator, empty) = match operator {
                Operator::In => (Operator::Equals, " or ", "false"),
                _ => (Operator::NotEquals, " and ", "true"),
            };
            let conditions = slugs
                .iter()
                .filter_map(|slug| self.condition(at, condition, operator, slug).transpose());
            let conditions = conditions.collect::<Result<_>>()?;
            return Ok(joined(separator, conditions).or_else(|| Some(empty.into())));
        }
        if let Value::Object(filter) = value
            && matches!(
                operator,
                Operator::Contains | Operator::Equals | Operator::NotEquals
            )
            && let Some(sql) = self.related_documents(at, condition, &path, operator, filter)?
        {
            return Ok(Some(sql));
        }
        let positive = match operator {
            Operator::NotEquals => Some(Operator::Equals),
            Operator::NotIn => Some(Operator::In),
            Operator::NotLike => Some(Operator::Like),
            _ => None,
        };
        if let Some(positive) = positive {
            let mut rows = self.nested();
            let (target, has_crossed) = rows.resolve(at, &path, value)?;
            if !has_crossed
                && rows.joins.iter().any(|join| join.is_rows)
                && is_comparable(&target, positive, value)
            {
                let condition = compare(&target, positive, value, rules)?;
                return Ok(match condition {
                    Some(condition) => rows_exist(&rows.joins, Some(condition)).map(negated),
                    None => None,
                });
            }
        }
        if operator == Operator::All {
            return self.all(at, &condition.path, &path, value).map(Some);
        }
        let (target, _) = self.resolve(at, &path, value)?;
        if rules.dialect == Dialect::Sqlite
            && let Operator::Near | Operator::Within | Operator::Intersects = operator
        {
            return Err(Error::query([format!("{}.{operator}", condition.path)]));
        }
        if operator == Operator::Near
            && let Target::Column { column, kind, .. } = &target
            && kind == &ColumnKind::Geometry
            && let Some((condition, distance)) = near(column, value)
        {
            self.near = Some(distance);
            return Ok(Some(condition));
        }
        compare(&target, operator, value, rules)
    }

    fn all(&mut self, at: &At<'a>, name: &str, path: &[String], value: &Value) -> Result<Sql> {
        let error = || Error::query([format!("{}.all", name.replace("__", "."))]);
        let values = list(value).ok_or_else(error)?;
        if values.iter().any(Value::is_null) {
            return Err(error());
        }
        if values.is_empty() {
            return Ok("false".into());
        }
        let mut related = self.nested();
        let (step, used) = related.step(at.clone(), path, &Value::Null)?;
        if let Step::Entered(document, is_join) = step {
            let rest = &path[used..];
            if is_join {
                let (step, _) = self.step(at.clone(), path, &Value::Null)?;
                let Step::Entered(document, _) = step else {
                    return Err(error());
                };
                return self.all(&document, name, rest, value);
            }
            let condition = related.all(&document, name, rest, value)?;
            return rows_exist(&related.joins, Some(condition)).ok_or_else(error);
        }
        let locale = at.locale.clone();
        let rules = Rules {
            handlers: &self.store.handlers,
            locale: locale.as_deref(),
            path: name,
            dialect: self.store.schema.options.dialect,
        };
        let conditions = values.iter().map(|value| {
            let mut rows = self.nested();
            let (target, _) = rows.resolve(at, path, value)?;
            if !is_comparable(&target, Operator::Equals, value) {
                return Ok("false".into());
            }
            let condition = compare(&target, Operator::Equals, value, rules)?;
            let Some(condition) = condition else {
                return Ok("false".into());
            };
            Ok(rows_exist(&rows.joins, Some(condition.clone())).unwrap_or(condition))
        });
        let conditions = conditions.collect::<Result<Vec<_>>>()?;
        joined(" and ", conditions).ok_or_else(error)
    }

    fn related_documents(
        &mut self,
        at: &At<'a>,
        condition: &Condition,
        path: &[String],
        operator: Operator,
        filter: &Document,
    ) -> Result<Option<Sql>> {
        let mut rows = self.nested();
        let mut start = at.clone();
        let mut rest = path;
        let target = loop {
            let (step, used) = rows.step(start, rest, &Value::Null)?;
            match step {
                Step::Found(target) => break target,
                Step::Entered(related, _) if used < rest.len() => {
                    start = related;
                    rest = &rest[used..];
                }
                Step::Entered(related, _) if operator == Operator::NotEquals => {
                    let condition = rows.filter(&related, &Where::from(filter.clone()))?;
                    return Ok(rows_exist(&rows.joins, condition).map(negated));
                }
                Step::Entered(..) => {
                    if operator != Operator::Contains {
                        return Ok(None);
                    }
                    let mut start = at.clone();
                    let mut rest = path;
                    loop {
                        let (step, used) = self.step(start, rest, &Value::Null)?;
                        let Step::Entered(related, _) = step else {
                            return Ok(None);
                        };
                        rest = &rest[used..];
                        if rest.is_empty() {
                            return self.filter(&related, &Where::from(filter.clone()));
                        }
                        start = related;
                    }
                }
            }
        };
        let Target::Column {
            column,
            stored: Stored::Related(slug),
            ..
        } = target
        else {
            return Ok(None);
        };
        if operator == Operator::Equals && filter.is_empty() {
            return Ok(Some("true".into()));
        }
        let entity = self.store.collection(&slug)?;
        let matching = |filter: &Where| -> Result<Sql> {
            let mut nested = self.nested();
            let alias = nested.alias();
            let related = At::new(entity, &alias, at.locale.as_deref());
            let condition = nested.filter(&related, filter)?;
            let mut sql = Sql::from("exists (select 1 from ");
            sql.table(&entity.rows.table).push(" ").push(&alias);
            for join in &nested.joins {
                sql.push(" left join ").append(join.source());
                sql.push(" on ").append(join.condition());
            }
            sql.push(" where ").push(&alias).push(".\"id\" = ");
            sql.append(column.clone());
            if let Some(condition) = condition {
                sql.push(" and ").append(condition);
            }
            sql.push(")");
            Ok(sql)
        };
        let matches = matching(&Where::from(filter.clone()))?;
        let in_rows =
            |condition: Sql| rows_exist(&rows.joins, Some(condition.clone())).unwrap_or(condition);
        Ok(Some(match operator {
            Operator::Contains => in_rows(matches),
            Operator::NotEquals => negated(in_rows(matches)),
            _ => {
                let mut fails = negated(matches);
                if let Some(readable) = &condition.related_access {
                    fails.push(" and ").append(matching(readable)?);
                }
                negated(in_rows(fails))
            }
        }))
    }

    pub fn order(&mut self, at: &At<'a>, sort: Option<&Sort>) -> Vec<Order> {
        let has_created_at = at.nodes.iter().any(|node| node.name == "createdAt");
        let fallback = if has_created_at { "createdAt" } else { "id" };
        let mut keys: Vec<(String, bool)> = sort
            .into_iter()
            .flat_map(Sort::keys)
            .map(|key| (key.path.into(), key.descending))
            .collect();
        if !keys.iter().any(|(path, _)| path == fallback) {
            keys.push((fallback.into(), true));
        }
        if let Some(distance) = self.near.take() {
            return vec![Order {
                value: distance,
                descending: false,
                is_own: true,
            }];
        }
        let mut order = Vec::new();
        for (index, (path, descending)) in keys.into_iter().enumerate() {
            let known = self.joins.len();
            match self.resolve(at, &segments(&path), &Value::Null) {
                Ok((Target::Column { column, .. }, _)) => {
                    self.has_sort |= index == 0;
                    order.push(Order {
                        is_own: column.starts_with(&at.doc),
                        value: column,
                        descending,
                    });
                }
                _ => {
                    self.has_unused_joins |= self.joins.len() > known;
                    self.joins.truncate(known);
                }
            }
        }
        order
    }
}
