use std::collections::{HashMap, HashSet};

use cargohold_contracts::{Database, Result, SanitizedConfig, db::DbContext};
use cargohold_sql::Schema;

use super::run;
use crate::{
    predefined::variants::{Direction, RUN, Step, TableRenames, check_tables, plan, steps},
    sqlite::{
        change::Change,
        diff::rename_column,
        read::read,
        snapshot::{Snapshot, shared},
    },
};

pub fn rename(
    snapshot: &mut Snapshot,
    plan: Vec<TableRenames>,
    doing: &str,
    direction: Direction,
    taken: &mut HashSet<String>,
) -> Result<Vec<Change>> {
    let tables = snapshot.tables.iter();
    let mut tables: HashMap<_, _> = tables
        .map(|(name, table)| (name.clone(), shared(table)))
        .collect();
    check_tables(&plan, doing, |name| tables.get(name))?;
    let mut changes = Vec::new();
    for renames in plan {
        let name = renames.table.clone();
        let Some(mut table) = tables.remove(&name) else {
            continue;
        };
        for step in steps(&mut table, renames, direction, taken)? {
            let (from, to) = match step {
                Step::Column { from, to } => {
                    rename_column(snapshot, &name, &from, &to);
                    changes.push(Change::RenameColumn {
                        table: name.clone(),
                        from,
                        to,
                    });
                    continue;
                }
                Step::Index { from, to } => (from, to.to),
            };
            let table = &mut snapshot.tables[&name];
            if let Some(mut index) = table.indexes.shift_remove(&from) {
                index.name.clone_from(&to);
                table.indexes.insert(to, index.clone());
                changes.push(Change::DropIndex(from));
                changes.push(Change::CreateIndex {
                    table: table.clone(),
                    index,
                });
            }
        }
    }
    Ok(changes)
}

pub async fn migrate(
    db: &dyn Database,
    ctx: &DbContext,
    config: &SanitizedConfig,
    schema: &Schema,
    direction: Direction,
) -> Result<()> {
    let mut snapshot = read(db, ctx).await?;
    let tables = snapshot.tables.iter();
    let names = tables.flat_map(|(name, table)| std::iter::once(name).chain(table.indexes.keys()));
    let mut taken = names.cloned().collect();
    let plan = plan(config, schema, direction);
    let changes = rename(&mut snapshot, plan, RUN, direction, &mut taken)?;
    let statements: Vec<_> = changes.iter().flat_map(Change::sql).collect();
    run(db, ctx, &statements).await
}
