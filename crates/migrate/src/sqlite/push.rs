use std::collections::HashMap;

use cargohold_contracts::{
    Database, Result, Value,
    db::{DbContext, Execute, Prompt, PushSchema, PushedSchema},
};
use cargohold_sql::Schema;

use super::{
    change::{Change, quote, sql},
    diff::changes,
    read::read,
    snapshot::Snapshot,
};
use crate::{
    filter::TablesFilter,
    push::{check_row_id_table, confirm, mark, run},
};

#[derive(Default)]
pub struct Plan {
    pub statements: Vec<String>,
    pub warnings: Vec<String>,
    emptied: usize,
}

pub async fn push(
    db: &dyn Database,
    ctx: &DbContext,
    schema: &Schema,
    filter: &TablesFilter,
    args: &PushSchema,
) -> Result<PushedSchema> {
    let mut before = read(db, ctx).await?;
    before.tables.retain(|name, _| filter.matches(name));
    before.views.retain(|name, _| filter.matches(name));
    let after = Snapshot::of(schema, &before)?;
    for (name, table) in &after.tables {
        if let Some(existing) = before.tables.get(name) {
            check_row_id_table(name, &existing.columns, &table.columns)?;
        }
    }
    let plan = Plan::new(db, ctx, &before, &after, args.prompt.as_deref()).await?;
    let is_accepted = confirm(&plan.warnings, !plan.warnings.is_empty(), args)?;
    if is_accepted {
        plan.apply(db, ctx).await?;
        if schema.tables.contains_key("payload_migrations") {
            let now = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
            mark(db, ctx, "payload_migrations", now).await?;
        }
    }
    Ok(PushedSchema {
        cancelled: !is_accepted,
        statements: plan.statements,
        warnings: plan.warnings,
    })
}

impl Plan {
    pub async fn new(
        db: &dyn Database,
        ctx: &DbContext,
        before: &Snapshot,
        after: &Snapshot,
        prompt: Option<&dyn Prompt>,
    ) -> Result<Self> {
        let changes = changes(before, after, prompt)?;
        let mut plan = Self::default();
        let renamed: HashMap<&str, &str> = changes
            .iter()
            .filter_map(|change| match change {
                Change::RenameTable { from, to } => Some((to.as_str(), from.as_str())),
                _ => None,
            })
            .collect();
        let old_table = |table: &str| quote(renamed.get(table).copied().unwrap_or(table));
        let count = async |what: &str, table: &str| -> Result<i64> {
            let query = format!("select count({what}) as count from {}", old_table(table));
            let rows = db.execute(ctx, Execute::new(query)).await?;
            let count = rows.first().and_then(|row| row.get("count"));
            Ok(count.and_then(Value::as_i64).unwrap_or_default())
        };
        for change in &changes {
            let (table, dropped, required) = match change {
                Change::DropView(name) => {
                    plan.warn(&format!("delete the view \"{name}\""));
                    continue;
                }
                Change::DropTable(name) => {
                    let count = count("*", name).await?;
                    if count > 0 {
                        plan.warn(&format!("delete {name} table with {count} items"));
                    }
                    continue;
                }
                Change::DropColumn { table, column } => {
                    (table, std::slice::from_ref(column), &[][..])
                }
                Change::Rebuild(rebuild) => (
                    &rebuild.table.name,
                    rebuild.dropped.as_slice(),
                    rebuild.required.as_slice(),
                ),
                _ => continue,
            };
            for column in dropped {
                let count = count(&quote(column), table).await?;
                if count > 0 {
                    plan.warn(&format!(
                        "delete {column} column in {table} table with {count} items"
                    ));
                }
            }
            let items = match required {
                [] => 0,
                _ => count("*", table).await?,
            };
            if items > 0 {
                for column in required {
                    plan.warn(&format!(
                        "add not-null {column} column without default value to {table} table, \
                         which contains {items} items"
                    ));
                }
                plan.statements
                    .push(format!("DELETE FROM {};", old_table(table)));
            }
        }
        plan.emptied = plan.statements.len();
        plan.statements.extend(sql(&changes));
        Ok(plan)
    }

    pub async fn apply(&self, db: &dyn Database, ctx: &DbContext) -> Result<()> {
        let (emptied, changes) = self.statements.split_at(self.emptied);
        for statements in [emptied, changes] {
            if !statements.is_empty() {
                run(db, ctx, &statements.join("\n")).await?;
            }
        }
        Ok(())
    }

    fn warn(&mut self, warning: &str) {
        self.warnings.push(format!("· You're about to {warning}"));
    }
}
