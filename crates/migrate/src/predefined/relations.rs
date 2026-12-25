use std::collections::HashSet;

use cargohold_contracts::{Error, Result, db::Prompt};
use cargohold_sql::{
    Schema,
    layout::{Entity, Layout, Node, NodeKind, Rows, Stored},
};

use crate::{
    diff::{Mode, changes},
    snapshot::{Column, Snapshot, Table, key, schema_name},
    statement::{ColumnChange, Name, Statement, column_type, literal, quote, sql},
};

struct Moves<'a> {
    before: &'a Snapshot,
    after: &'a Snapshot,
    schema: &'a Schema,
    old: &'a Table,
    aliases: usize,
    columns: HashSet<(String, String)>,
    sql: Vec<String>,
}

#[derive(Clone)]
struct Place {
    row: String,
    joins: String,
    pattern: String,
    depth: usize,
}

pub fn path_pattern(name: &str) -> String {
    let mut pattern = String::new();
    for letter in name.chars() {
        if !letter.is_ascii_alphanumeric() && letter != '_' {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern
}

impl Place {
    fn field(&self, name: &str) -> Self {
        let mut pattern = self.pattern.clone();
        if self.depth > 0 {
            pattern += "\\.";
        }
        pattern += &path_pattern(name);
        Self {
            pattern,
            depth: self.depth + 1,
            ..self.clone()
        }
    }
}

impl<'a> Moves<'a> {
    fn table(&self, name: &str) -> String {
        Name::new(schema_name(self.schema), name).to_string()
    }

    fn entity(&mut self, entity: &Entity) {
        let place = Place {
            row: "doc".into(),
            joins: format!(
                "join {} doc on doc.id = old.parent_id",
                self.table(&entity.rows.table)
            ),
            pattern: String::new(),
            depth: 0,
        };
        self.fields(&entity.rows, &entity.rows.fields, &place);
    }

    fn fields(&mut self, rows: &Rows, fields: &[Node], place: &Place) {
        for node in fields {
            let place = place.field(&node.name);
            match &node.kind {
                NodeKind::Group(fields) => self.fields(rows, fields, &place),
                NodeKind::Array(rows) => {
                    let parent = format!("{}.id", place.row);
                    self.rows(rows, &place, &parent, "");
                }
                NodeKind::Blocks(blocks) => {
                    let path = format!(
                        " and {{row}}._path = array_to_string((string_to_array(old.path, '.'))[:{}], '.')",
                        place.depth
                    );
                    for block in blocks {
                        self.rows(&block.rows, &place, "old.parent_id", &path);
                    }
                }
                NodeKind::Column(node) => {
                    if let Stored::Related(slug) = &node.stored
                        && !slug.is_empty()
                    {
                        self.column(rows, &node.column.name, node.in_locales, slug, &place);
                    }
                }
                _ => {}
            }
        }
    }

    fn rows(&mut self, rows: &Rows, place: &Place, parent: &str, condition: &str) {
        self.aliases += 1;
        let row = format!("row_{}", self.aliases);
        let depth = place.depth + 1;
        let mut joins = format!(
            "{}\njoin {} {row} on {row}._parent_id = {parent} \
             and {row}._order = split_part(old.path, '.', {depth})::int + 1{}",
            place.joins,
            self.table(&rows.table),
            condition.replace("{row}", &row),
        );
        if rows.has_locale && self.old.columns.contains_key("locale") {
            joins += &format!(" and {row}._locale::text = old.locale::text");
        }
        let place = Place {
            row,
            joins,
            pattern: format!("{}\\.\\d+", place.pattern),
            depth,
        };
        self.fields(rows, &rows.fields, &place);
    }

    fn column(&mut self, rows: &Rows, column: &str, in_locales: bool, slug: &str, place: &Place) {
        let target = self.schema.table_name(&cargohold_sql::snake_case(slug));
        let mut foreign_keys = self.old.foreign_keys.values();
        let old = foreign_keys.find(|foreign_key| Some(foreign_key.table_to.as_str()) == target);
        let Some(old) = old.and_then(|foreign_key| foreign_key.columns_from.first()) else {
            return;
        };
        let name = match &rows.locales {
            Some(locales) if in_locales => locales,
            _ => &rows.table,
        };
        let own_key = key(schema_name(self.schema), name);
        let has_column = |snapshot: &Snapshot| {
            let table = snapshot.tables.get(&own_key);
            table.is_some_and(|table| table.columns.contains_key(column))
        };
        if has_column(self.before) || !has_column(self.after) {
            return;
        }
        self.columns.insert((name.clone(), column.into()));
        let (own, new, old_table) = (self.table(name), quote(column), self.table(&self.old.name));
        let (row, old) = (&place.row, format!("old.{}", quote(old)));
        let from = format!(
            "from (select * from {old_table} where path ~ {} offset 0) old\n{}\nwhere {old} is not null",
            literal(&format!("^{}$", place.pattern)),
            place.joins,
        );
        if in_locales {
            if !self.old.columns.contains_key("locale") {
                return;
            }
            let locale = &self.after.tables[&own_key].columns["_locale"];
            let locale = column_type(locale);
            self.sql.push(format!(
                "insert into {own} (_locale, _parent_id, {new})\n\
                 select distinct on ({row}.id, old.locale) old.locale::text::{locale}, {row}.id, {old}\n\
                 {from} and old.locale is not null and not exists (select from {own} own\n\
                 where own._parent_id = {row}.id and own._locale::text = old.locale::text)\n\
                 order by {row}.id, old.locale, old.id desc;"
            ));
            self.sql.push(format!(
                "update {own} own set {new} = moved.value from (\n\
                 select distinct on ({row}.id, old.locale) {row}.id, old.locale, {old} as value\n\
                 {from} and old.locale is not null order by {row}.id, old.locale, old.id desc\n\
                 ) moved where own._parent_id = moved.id and own._locale::text = moved.locale::text;"
            ));
        } else {
            self.sql.push(format!(
                "update {own} own set {new} = moved.value from (\n\
                 select distinct on ({row}.id) {row}.id, {old} as value\n\
                 {from} order by {row}.id, old.id\n\
                 ) moved where own.id = moved.id;"
            ));
        }
        self.sql.push(format!(
            "delete from {old_table} where id in (select old.id {from});"
        ));
    }
}

fn without_not_null(column: &Column) -> Column {
    Column {
        not_null: false,
        ..column.clone()
    }
}

fn set_not_null(table: &Name, column: &Column) -> Statement {
    let change = Box::new(ColumnChange::SetNotNull);
    Statement::AlterColumn(table.clone(), column.clone(), change)
}

fn split(
    statements: Vec<Statement>,
    moved: &HashSet<(String, String)>,
) -> (Vec<Statement>, Vec<Statement>) {
    let (mut first, mut required, mut last) = (Vec::new(), Vec::new(), Vec::new());
    for statement in statements {
        match statement {
            Statement::AddColumn(table, column) if column.not_null && column.default.is_none() => {
                required.push(set_not_null(&table, &column));
                first.push(Statement::AddColumn(table, without_not_null(&column)));
            }
            Statement::CreateTable(mut table) => {
                let name = Name::of(&table);
                for column in table.columns.values_mut() {
                    let place = (table.name.clone(), column.name.clone());
                    if column.not_null && moved.contains(&place) {
                        required.push(set_not_null(&name, column));
                        column.not_null = false;
                    }
                }
                first.push(Statement::CreateTable(table));
            }
            Statement::CreateSchema(_)
            | Statement::RenameSchema { .. }
            | Statement::CreateEnum(_)
            | Statement::MoveEnum { .. }
            | Statement::RenameEnum { .. }
            | Statement::AddEnumValue { .. }
            | Statement::MoveTable { .. }
            | Statement::RenameTable { .. }
            | Statement::RenameColumn { .. }
            | Statement::AddColumn(..) => first.push(statement),
            _ => last.push(statement),
        }
    }
    required.append(&mut last);
    (first, required)
}

pub fn create(
    before: &Snapshot,
    after: &Snapshot,
    schema: &Schema,
    layout: &Layout,
    prompt: Option<&dyn Prompt>,
) -> Result<Vec<String>> {
    for (key, table) in &before.tables {
        let wanted = after.tables.get(key);
        let is_wanted = wanted.is_some_and(|table| table.columns.contains_key("_uuid"));
        let is_row = table.columns.contains_key("_order") && table.columns.contains_key("id");
        if is_wanted && is_row && !table.columns.contains_key("_uuid") {
            return Err(Error::internal(format!(
                "The rows of {key} have no row IDs of version 4 yet. Create the predefined \
                 migration row-ids first."
            )));
        }
    }
    let mut columns = HashSet::new();
    let mut moves = Vec::new();
    for entity in layout.entities() {
        let old = format!("{}{}", entity.rows.table, schema.options.relations_suffix);
        let Some(old) = before.tables.get(&key(schema_name(schema), &old)) else {
            continue;
        };
        let mut own = Moves {
            before,
            after,
            schema,
            old,
            aliases: 0,
            columns: HashSet::new(),
            sql: Vec::new(),
        };
        own.entity(entity);
        columns.extend(own.columns);
        moves.append(&mut own.sql);
    }
    let (first, last) = split(changes(before, after, Mode::Migration, prompt)?, &columns);
    let mut statements = sql(&first);
    statements.append(&mut moves);
    statements.extend(sql(&last));
    Ok(statements)
}
