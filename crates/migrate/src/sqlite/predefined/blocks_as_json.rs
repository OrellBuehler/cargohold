use cargohold_contracts::{
    Database, DocumentExt, Error, Result,
    db::{DbContext, Execute, ExecuteScript},
};
use cargohold_sql::{Context, Schema, Store, layout::Layout};
use indexmap::IndexMap;

use super::run;
use crate::{
    predefined::blocks_as_json::{Create, Step, block_paths, copy, options},
    sqlite::{
        change::{Change, column_sql, quote},
        diff::changes,
        read::read,
        snapshot::{Snapshot, Table},
    },
    statement::literal,
};

const ROWS: usize = 500;

pub struct Steps {
    pub snapshot: Snapshot,
    pub before: String,
    pub after: String,
}

pub fn create(store: &Store, previous: &Snapshot) -> Result<Steps> {
    let of = |as_json| {
        let schema = Schema::new(&store.config, options(store, as_json))?;
        Snapshot::of(&schema, previous)
    };
    let (old, snapshot) = (of(false)?, of(true)?);
    let mut added = old.clone();
    let mut relaxed = snapshot.clone();
    let mut required = Vec::new();
    for (name, table) in &snapshot.tables {
        let Some(existing) = added.tables.get_mut(name) else {
            let mut table = table.clone();
            table.indexes.clear();
            added.tables.insert(name.clone(), table);
            continue;
        };
        for (key, column) in &table.columns {
            if existing.columns.contains_key(key) {
                continue;
            }
            if column.not_null {
                relaxed.tables[name].columns[key].not_null = false;
                let (table, key) = (quote(name), quote(key));
                let column = column_sql(column);
                required.push(format!(
                    "ALTER TABLE {table} ALTER COLUMN {key} TO {column};"
                ));
            }
            let column = relaxed.tables[name].columns[key].clone();
            existing.columns.insert(key.clone(), column);
        }
    }
    let text = |changes: &[Change]| changes.iter().flat_map(Change::sql).collect::<Vec<_>>();
    let before = text(&changes(&old, &added, Some(&Create))?);
    let mut rest = changes(&added, &relaxed, Some(&Create))?;
    order(&mut rest, &added.tables)?;
    let mut after = text(&rest);
    after.extend(required);
    Ok(Steps {
        snapshot,
        before: before.join("\n"),
        after: after.join("\n"),
    })
}

fn order(changes: &mut Vec<Change>, tables: &IndexMap<String, Table>) -> Result<()> {
    let is_used = |name: &str, dropped: &[String]| {
        tables.values().any(|table| {
            let mut keys = table.foreign_keys.values();
            table.name != name
                && !dropped.contains(&table.name)
                && keys.any(|key| key.table_to == name)
        })
    };
    let mut waiting = Vec::new();
    for change in changes.iter() {
        match change {
            Change::DropTable(name) => waiting.push(name.clone()),
            Change::Rebuild(rebuild) if is_used(&rebuild.table.name, &[]) => {
                return Err(Error::internal(format!(
                    "The blocks-as-json migration cannot rebuild the table {}, because other \
                     tables use it.",
                    rebuild.table.name
                )));
            }
            _ => {}
        }
    }
    let mut dropped = Vec::new();
    while !waiting.is_empty() {
        let (free, used): (Vec<_>, Vec<_>) = waiting
            .into_iter()
            .partition(|name| !is_used(name, &dropped));
        if free.is_empty() {
            return Err(Error::internal(format!(
                "The blocks-as-json migration cannot delete the tables {}, because other tables \
                 use them.",
                used.join(", ")
            )));
        }
        dropped.extend(free);
        waiting = used;
    }
    let mut dropped = dropped.into_iter();
    for change in changes {
        if let Change::DropTable(name) = change {
            name.clone_from(&dropped.next().unwrap_or_default());
        }
    }
    Ok(())
}

pub async fn migrate(
    db: &dyn Database,
    ctx: &DbContext,
    store: &Store,
    context: Context<'_>,
    before: String,
    after: String,
) -> Result<()> {
    db.execute_script(ctx, ExecuteScript::new(before)).await?;
    copy(store, context).await?;
    delete_leftovers(db, ctx, store).await?;
    db.execute_script(ctx, ExecuteScript::new(after)).await
}

fn is_within(path: &str, blocks: &[Step]) -> bool {
    let mut parts = path.split('.');
    let is_same = blocks.iter().all(|step| match (step, parts.next()) {
        (Step::Field(name), Some(part)) => name == part,
        (Step::Row, Some(part)) => part.parse::<usize>().is_ok(),
        (_, None) => false,
    });
    is_same && parts.next().is_some()
}

async fn delete_leftovers(db: &dyn Database, ctx: &DbContext, store: &Store) -> Result<()> {
    let tables = Schema::new(&store.config, options(store, false))?;
    let layout = Layout::new(&store.config, &tables)?;
    let existing = read(db, ctx).await?.tables;
    let mut statements = Vec::new();
    for (table, blocks) in block_paths(&layout) {
        if !existing.contains_key(table) {
            continue;
        }
        let table = quote(table);
        let query = Execute::new(format!("select distinct path from {table}"));
        let paths = db.execute(ctx, query).await?;
        let paths = paths.iter().filter_map(|row| row.text("path"));
        let paths = paths.filter(|path| blocks.iter().any(|blocks| is_within(path, blocks)));
        let paths: Vec<_> = paths.map(literal).collect();
        statements.extend(paths.chunks(ROWS).map(|paths| {
            let paths = paths.join(", ");
            format!("delete from {table} where path in ({paths});")
        }));
    }
    run(db, ctx, &statements).await
}
