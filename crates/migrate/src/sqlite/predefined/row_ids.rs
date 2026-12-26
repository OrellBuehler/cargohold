use std::collections::HashMap;

use cargohold_contracts::{
    Database, DocumentExt, Error, Result, Value,
    db::{DbContext, Execute},
};
use cargohold_sql::{IdColumn, new_uuid, value_text};

use super::run;
use crate::{
    predefined::row_ids::{NUMBER, Plan, PlanTable, convert, drifted, id_type, numbered},
    snapshot::{self, key},
    sqlite::{
        change::{Change, quote},
        read::read,
        snapshot::{Index, Snapshot, shared},
    },
    statement::literal,
};

const ROWS: usize = 500;

fn view(snapshot: &Snapshot) -> snapshot::Snapshot {
    let tables = snapshot.tables.iter();
    let tables = tables.map(|(name, table)| (key("", name), shared(table)));
    snapshot::Snapshot {
        tables: tables.collect(),
        ..snapshot::Snapshot::default()
    }
}

pub fn plan(before: &Snapshot, after: &Snapshot, id: IdColumn) -> Result<(Snapshot, Option<Plan>)> {
    let (converted, mut tables) = convert(&view(before), &view(after))?;
    let mut snapshot = before.clone();
    if tables.is_empty() {
        return Ok((snapshot, None));
    }
    let names: HashMap<_, _> = tables
        .iter()
        .map(|table| (table.key.clone(), table.name.clone()))
        .collect();
    let mut create_statements = Vec::new();
    let mut index_statements = Vec::new();
    for plan in &mut tables {
        let changed = &converted.tables[&plan.key];
        let table = &mut snapshot.tables[&plan.name];
        if plan.conversion.is_some() {
            for name in ["id", "_uuid"] {
                let column = after.tables[&plan.name].columns[name].clone();
                table.columns.insert(name.into(), column);
            }
        }
        for reference in &mut plan.foreign_keys {
            let column = &reference.column;
            table.columns[column].kind = changed.columns[column].kind.clone();
            reference.target = names[&reference.target].clone();
        }
        for (name, index) in &changed.indexes {
            if table.indexes.contains_key(name) {
                continue;
            }
            let columns = index.columns.iter();
            let index = Index {
                name: name.clone(),
                columns: columns.map(|column| column.expression.clone()).collect(),
                is_unique: index.is_unique,
                filter: index.filter.clone(),
            };
            table.indexes.insert(name.clone(), index);
        }
        plan.key.clone_from(&plan.name);
        let mut temporary = table.clone();
        temporary.name.clone_from(&plan.temporary);
        create_statements.extend(Change::CreateTable(temporary).sql());
        index_statements.extend(table.indexes.values().flat_map(|index| {
            let create = Change::CreateIndex {
                table: table.clone(),
                index: index.clone(),
            };
            create.sql()
        }));
    }
    let plan = Plan {
        create_statements,
        dialect: "sqlite".into(),
        id_type: id_type(id),
        index_statements,
        tables,
    };
    Ok((snapshot, Some(plan)))
}

pub async fn migrate(db: &dyn Database, ctx: &DbContext, plan: &str) -> Result<()> {
    let plan: Plan = serde_json::from_str(plan)?;
    if plan.dialect != "sqlite" {
        return Err(Error::internal(format!(
            "The row ID migration was made for {}, not for SQLite.",
            plan.dialect
        )));
    }
    run(db, ctx, &["PRAGMA foreign_keys=OFF;".into()]).await?;
    let snapshot = read(db, ctx).await?;
    let is_converted = plan.check_progress(|table| {
        let mut tables = snapshot.tables.iter();
        let table = tables.find(|(name, _)| name.eq_ignore_ascii_case(&table.name));
        ["id", "_uuid"].map(|name| table.is_some_and(|(_, it)| it.columns.contains_key(name)))
    })?;
    if is_converted {
        return Ok(());
    }
    check(db, ctx, &plan, &snapshot).await?;
    let mut ids = HashMap::new();
    if plan.id_type != "number" {
        for table in plan.tables.iter().filter(|it| it.conversion.is_some()) {
            ids.insert(&table.key, uuids(db, ctx, table, &plan.id_type).await?);
        }
    }
    let statements = plan.statements(|table| match ids.get(&table.key) {
        Some(ids) => ids.clone(),
        None => numbered(table, NUMBER),
    })?;
    run(db, ctx, &statements).await
}

async fn check(db: &dyn Database, ctx: &DbContext, plan: &Plan, snapshot: &Snapshot) -> Result<()> {
    let find = |name: &str| {
        let mut tables = plan.tables.iter();
        tables.find(|table| table.name.eq_ignore_ascii_case(name))
    };
    for (name, table) in &snapshot.tables {
        let mut keys = table.foreign_keys.values();
        let reference = keys.find(|key| find(&key.table_to).is_some());
        match (find(name), reference) {
            (None, Some(reference)) => return Err(drifted(name, &reference.table_to)),
            (Some(plan), _)
                if table
                    .indexes
                    .keys()
                    .any(|it| !plan.known_indexes.contains(it)) =>
            {
                return Err(customized(name));
            }
            _ => {}
        }
    }
    let triggers = Execute::new("select tbl_name from sqlite_master where type = 'trigger'");
    for trigger in db.execute(ctx, triggers).await? {
        if let Some(table) = trigger.text("tbl_name").and_then(find) {
            return Err(customized(&table.name));
        }
    }
    Ok(())
}

fn customized(table: &str) -> Error {
    Error::internal(format!(
        "Table {table} has custom triggers or indexes. Write a custom row ID migration to \
         preserve them."
    ))
}

async fn uuids(
    db: &dyn Database,
    ctx: &DbContext,
    table: &PlanTable,
    id_type: &str,
) -> Result<Vec<String>> {
    let query = format!("select id from {} order by id", quote(&table.name));
    let rows = db.execute(ctx, Execute::new(query)).await?;
    let mapped = rows.iter().map(|row| {
        let id = match &row["id"] {
            Value::String(id) => literal(id),
            id => value_text(id).unwrap_or_else(|| "null".into()),
        };
        Ok(format!("({id}, '{}')", new_uuid(id_type == "uuidv7")?))
    });
    let mapped = mapped.collect::<Result<Vec<_>>>()?;
    let mapping = quote(&table.mapping);
    let inserts = mapped.chunks(ROWS);
    let inserts = inserts.map(|rows| format!("insert into {mapping} values {};", rows.join(", ")));
    Ok(inserts.collect())
}
