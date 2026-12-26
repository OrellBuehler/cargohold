use std::collections::{HashMap, HashSet};

use cargohold_contracts::{
    Database, Document, Error, Result, Value,
    db::{Create, DbContext, Execute, ExecuteScript, Prompt, PushSchema, PushedSchema},
    document,
};
use cargohold_sql::{ColumnKind, Schema, value_text};
use indexmap::IndexMap;
use tracing::debug;

use crate::{
    database,
    diff::{Mode, changes},
    filter::TablesFilter,
    snapshot::{Column, Snapshot, key, or_public, schema_name},
    statement::{ColumnChange, Name, Statement, literal},
};

const MAX_NAME: usize = 63;
const GROUP: usize = 100;

pub async fn push(
    db: &dyn Database,
    ctx: &DbContext,
    schema: &Schema,
    filter: &TablesFilter,
    args: &PushSchema,
) -> Result<PushedSchema> {
    let mut columns = schema
        .tables
        .values()
        .flat_map(|table| table.columns.values());
    if columns.any(|column| column.kind == ColumnKind::Geometry) {
        run(db, ctx, "create extension if not exists postgis").await?;
    }
    let place = schema_name(schema);
    let mut before = database::read(db, ctx, or_public(place)).await?;
    before.tables.retain(|_, table| filter.matches(&table.name));
    before.views.retain(|_, view| filter.matches(&view.name));
    let mut after = Snapshot::of(schema, &before)?;
    shorten_names(&mut after);
    check_row_ids(&before, &after)?;
    let plan = Plan::new(db, ctx, before, after, args.prompt.as_deref()).await?;
    let is_accepted = confirm(&plan.warnings, plan.loses_data, args)?;
    if is_accepted {
        plan.apply(db, ctx).await?;
        if schema.tables.contains_key("payload_migrations") {
            let table = Name::new(place, "payload_migrations").to_string();
            mark(db, ctx, &table, "now()").await?;
        }
    }
    Ok(PushedSchema {
        cancelled: !is_accepted,
        statements: plan.statements,
        warnings: plan.warnings,
    })
}

pub(crate) fn confirm(warnings: &[String], loses_data: bool, args: &PushSchema) -> Result<bool> {
    if warnings.is_empty() || args.force_accept_warning {
        return Ok(true);
    }
    let warnings = warnings.join("\n");
    let mut message = format!("Warnings detected during schema push: \n\n{warnings}\n\n");
    if loses_data {
        message += "DATA LOSS WARNING: Possible data loss detected if schema is pushed.\n\n";
    }
    match &args.prompt {
        Some(prompt) => prompt.confirm(&format!(
            "{message}Accept warnings and push schema to database?"
        )),
        None => Err(Error::internal(format!(
            "{message}Nothing was changed, because this needs an answer in a terminal."
        ))),
    }
}

impl Plan {
    pub async fn new(
        db: &dyn Database,
        ctx: &DbContext,
        mut before: Snapshot,
        mut after: Snapshot,
        prompt: Option<&dyn Prompt>,
    ) -> Result<Self> {
        shorten_names(&mut after);
        keep_equal_defaults(db, ctx, &mut before, &after).await?;
        let statements = changes(&before, &after, Mode::Push, prompt)?;
        let mut plan = Self::default();
        for statement in &statements {
            plan.add(db, ctx, statement).await?;
            if matches!(statement, Statement::AddEnumValue { .. }) {
                plan.one_by_one = plan.statements.len();
            }
        }
        Ok(plan)
    }

    pub async fn apply(&self, db: &dyn Database, ctx: &DbContext) -> Result<()> {
        let (one_by_one, others) = self.statements.split_at(self.one_by_one);
        for statement in one_by_one {
            run(db, ctx, statement).await?;
        }
        for group in others.chunks(GROUP) {
            run(db, ctx, &group.join("\n")).await?;
        }
        Ok(())
    }
}

pub(crate) async fn run(db: &dyn Database, ctx: &DbContext, sql: &str) -> Result<()> {
    debug!("{sql}");
    db.execute_script(ctx, ExecuteScript::new(sql)).await
}

fn check_row_ids(before: &Snapshot, after: &Snapshot) -> Result<()> {
    for (key, table) in &after.tables {
        if let Some(existing) = before.tables.get(key) {
            check_row_id_table(&table.name, &existing.columns, &table.columns)?;
        }
    }
    Ok(())
}

pub(crate) fn check_row_id_table<T>(
    name: &str,
    existing: &IndexMap<String, T>,
    wanted: &IndexMap<String, T>,
) -> Result<()> {
    let has = |name: &&str| wanted.contains_key(*name);
    let is_row = ["_uuid", "_order", "_parent_id", "id"].iter().all(has);
    if is_row && existing.contains_key("id") && !existing.contains_key("_uuid") {
        return Err(Error::internal(format!(
            "Table \"{name}\" needs the v4 SQL array/block row ID migration. Back up the \
             database, turn off push, run migrate:create --file row-ids with the snapshot of \
             the previous tables, then migrate. A fresh database already uses the new layout."
        )));
    }
    Ok(())
}

fn shorten(name: &mut String) {
    name.truncate(name.floor_char_boundary(MAX_NAME));
}

fn shorten_names(snapshot: &mut Snapshot) {
    for values in snapshot.enums.values_mut() {
        shorten(&mut values.name);
    }
    for table in snapshot.tables.values_mut() {
        shorten(&mut table.name);
        for column in table.columns.values_mut() {
            shorten(&mut column.name);
            if column.type_schema.is_some() {
                shorten(&mut column.kind);
            }
        }
        for index in table.indexes.values_mut() {
            shorten(&mut index.name);
            let columns = index.columns.iter_mut();
            columns
                .filter(|column| !column.is_expression)
                .for_each(|column| shorten(&mut column.expression));
        }
        for foreign_key in table.foreign_keys.values_mut() {
            shorten(&mut foreign_key.name);
            shorten(&mut foreign_key.table_from);
            shorten(&mut foreign_key.table_to);
            foreign_key.columns_from.iter_mut().for_each(shorten);
            foreign_key.columns_to.iter_mut().for_each(shorten);
        }
        by_key(&mut table.columns, |column| column.name.clone());
        by_key(&mut table.indexes, |index| index.name.clone());
        by_key(&mut table.foreign_keys, |foreign_key| {
            foreign_key.name.clone()
        });
    }
    by_key(&mut snapshot.enums, |values| {
        key(&values.schema, &values.name)
    });
    by_key(&mut snapshot.tables, |table| {
        key(&table.schema, &table.name)
    });
}

fn by_key<T>(entries: &mut IndexMap<String, T>, key: impl Fn(&T) -> String) {
    let values = std::mem::take(entries).into_values();
    *entries = values.map(|value| (key(&value), value)).collect();
}

fn without_cast(sql: &str) -> &str {
    let Some(text) = sql.strip_prefix('\'') else {
        return sql;
    };
    let mut quotes = text.char_indices().filter(|(_, letter)| *letter == '\'');
    while let Some((end, _)) = quotes.next() {
        if text[end + 1..].starts_with('\'') {
            quotes.next();
        } else if text[end + 1..].is_empty() || text[end + 1..].starts_with("::") {
            return &sql[..end + 2];
        } else {
            return sql;
        }
    }
    sql
}

fn is_constant(sql: &str) -> bool {
    matches!(sql, "true" | "false")
        || without_cast(sql).ends_with('\'')
        || sql.parse::<f64>().is_ok()
        || sql.starts_with("E'")
}

async fn keep_equal_defaults(
    db: &dyn Database,
    ctx: &DbContext,
    before: &mut Snapshot,
    after: &Snapshot,
) -> Result<()> {
    let mut unclear: Vec<(&mut Column, Value)> = Vec::new();
    let mut query = Vec::new();
    for (key, table) in &mut before.tables {
        let Some(wanted) = after.tables.get(key) else {
            continue;
        };
        for (name, column) in &mut table.columns {
            let Some(wanted) = wanted.columns.get(name) else {
                continue;
            };
            let (Some(Value::String(old)), Some(value)) = (&column.default, &wanted.default) else {
                continue;
            };
            let new = value_text(value).unwrap_or_else(|| "null".into());
            if without_cast(old) == without_cast(&new) {
                column.default = Some(value.clone());
            } else if is_constant(old) && is_constant(&new) && column.type_schema.is_none() {
                let kind = &column.kind;
                query.push(format!("({old})::{kind}::text = ({new})::{kind}::text"));
                unclear.push((column, value.clone()));
            }
        }
    }
    if unclear.is_empty() {
        return Ok(());
    }
    let query = format!("select json_build_array({}) as equal", query.join(", "));
    let Ok(rows) = db.execute(ctx, Execute::new(query)).await else {
        return Ok(());
    };
    let equal = rows.first().and_then(|row| row.get("equal"));
    for (position, (column, value)) in unclear.into_iter().enumerate() {
        if equal.is_some_and(|equal| equal[position] == true) {
            column.default = Some(value);
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Plan {
    pub statements: Vec<String>,
    pub warnings: Vec<String>,
    loses_data: bool,
    one_by_one: usize,
    renamed: HashMap<Name, Name>,
    counts: HashMap<Name, i64>,
    seen: HashSet<String>,
}

impl Name {
    fn renamed(&self, name: &str) -> Self {
        Self::new(&self.schema, name)
    }
}

impl Plan {
    async fn count(&mut self, db: &dyn Database, ctx: &DbContext, table: &Name) -> Result<i64> {
        let mut name = table;
        while let Some(old) = self.renamed.get(name) {
            name = old;
        }
        if let Some(count) = self.counts.get(name) {
            return Ok(*count);
        }
        let query = format!("select count(*) as count from {name}");
        let rows = db.execute(ctx, Execute::new(query)).await?;
        let count = rows.first().and_then(|row| row.get("count")?.as_i64());
        let count = count.unwrap_or_default();
        self.counts.insert(name.clone(), count);
        Ok(count)
    }

    fn warn(&mut self, warning: String) {
        self.warnings.push(format!("· You're about to {warning}"));
        self.loses_data = true;
    }

    fn push(&mut self, sql: String) {
        if self.seen.insert(sql.clone()) {
            self.statements.push(sql);
        }
    }

    async fn add(
        &mut self,
        db: &dyn Database,
        ctx: &DbContext,
        statement: &Statement,
    ) -> Result<()> {
        match statement {
            Statement::RenameTable { from, name } => {
                self.renamed.insert(from.renamed(name), from.clone());
            }
            Statement::MoveTable { from, schema } => {
                self.renamed
                    .insert(Name::new(schema, &from.name), from.clone());
            }
            Statement::DropTable(table) => {
                let count = self.count(db, ctx, &Name::of(table)).await?;
                if count > 0 {
                    self.warn(format!("delete {} table with {count} items", table.name));
                }
            }
            Statement::DropView(view) if view.materialized => {
                let name = Name::new(&view.schema, &view.name);
                let count = self.count(db, ctx, &name).await?;
                if count > 0 {
                    self.warn(format!(
                        "delete \"{}\" materialized view with {count} items",
                        view.name
                    ));
                }
            }
            Statement::DropView(view) => {
                self.warn(format!("delete the view \"{}\"", view.name));
            }
            Statement::DropSequence(name) => {
                self.warn(format!("delete the sequence \"{}\"", name.name));
            }
            Statement::DisableRls(table) => {
                self.warn(format!("turn off row level security of {}", table.name));
            }
            Statement::DropPolicy(table, policy) => {
                let (policy, table) = (&policy.name, &table.name);
                self.warn(format!("delete the policy \"{policy}\" of {table}"));
            }
            Statement::DropColumn(table, column) => {
                let count = self.count(db, ctx, table).await?;
                if count > 0 {
                    let table = &table.name;
                    self.warn(format!(
                        "delete {column} column in {table} table with {count} items"
                    ));
                }
            }
            Statement::AddColumn(table, column) if column.not_null && column.default.is_none() => {
                let count = self.count(db, ctx, table).await?;
                if count > 0 {
                    self.warn(format!(
                            "add not-null {} column without default value, which contains {count} items",
                            column.name
                        ));
                    self.push(format!("truncate table {table} cascade;"));
                }
            }
            Statement::AlterColumn(table, _, change)
                if **change == ColumnChange::DropPrimaryKey =>
            {
                if self.count(db, ctx, table).await? > 0 {
                    self.warn(format!(
                            "change {} primary key. This statements may fail and you table may left without primary key",
                            table.name
                        ));
                }
                self.push(drop_primary_key(db, ctx, table).await?);
                return Ok(());
            }
            _ => {}
        }
        for sql in statement.sql() {
            self.push(sql);
        }
        Ok(())
    }
}

async fn drop_primary_key(db: &dyn Database, ctx: &DbContext, table: &Name) -> Result<String> {
    let query = format!(
        "select conname as name from pg_constraint where contype = 'p' and conrelid = {}::regclass",
        literal(&table.to_string())
    );
    let rows: Vec<Document> = db.execute(ctx, Execute::new(query)).await?;
    let name = rows.first().and_then(|row| row.get("name")?.as_str());
    let key = crate::snapshot::PrimaryKey {
        name: name.unwrap_or_default().into(),
        columns: Vec::new(),
    };
    let sql = Statement::DropPrimaryKey(table.clone(), key).sql();
    Ok(sql.concat())
}

pub(crate) async fn mark(db: &dyn Database, ctx: &DbContext, table: &str, now: &str) -> Result<()> {
    let update = format!("update {table} set updated_at = {now} where batch = -1 returning id");
    if db.execute(ctx, Execute::new(update)).await?.is_empty() {
        let data = document! { "name": "dev", "batch": -1 };
        let args = Create::new("payload-migrations", data).returning(false);
        db.create(ctx, args).await?;
    }
    Ok(())
}
