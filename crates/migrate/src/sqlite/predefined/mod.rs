mod blocks_as_json;
mod localize_status;
mod row_ids;
mod variants;

use std::collections::HashSet;

use cargohold_contracts::{
    Database, Error, Result,
    db::{DbContext, ExecuteScript, PredefinedMigration},
};
use cargohold_sql::{Context, Store};

use super::snapshot::Snapshot;
use crate::predefined::{
    Code, Created, call, call_blocks_as_json, call_row_ids, needed,
    variants::{CREATE, Direction, plan},
};

pub fn create(name: &str, store: &Store, previous: Option<Snapshot>) -> Result<Created> {
    let (config, schema) = (&store.config, &store.schema);
    let nothing = || Code::Nothing("");
    let change = |change: &dyn Fn(&mut Snapshot) -> Result<()>| match &previous {
        Some(before) => {
            let mut after = before.clone();
            change(&mut after)?;
            after.renew(before)?;
            after.to_json().map(Some)
        }
        None => Ok(None),
    };
    match name {
        "row-ids" => {
            let before = needed(name, previous)?;
            let after = Snapshot::of(schema, &before)?;
            let (mut snapshot, plan) = row_ids::plan(&before, &after, schema.options.id)?;
            snapshot.renew(&before)?;
            Ok(Created {
                snapshot: Some(snapshot.to_json()?),
                up: call_row_ids(plan)?,
                down: nothing(),
            })
        }
        "sizes-to-variants" => Ok(Created {
            snapshot: change(&|snapshot| {
                let direction = Direction::ToVariants;
                let plan = plan(config, schema, direction);
                variants::rename(snapshot, plan, CREATE, direction, &mut HashSet::new())?;
                Ok(())
            })?,
            up: call("SizesToVariants"),
            down: call("VariantsToSizes"),
        }),
        "localize-status" => Ok(Created {
            snapshot: change(&|snapshot| {
                localize_status::localize(snapshot, config, schema)?;
                Ok(())
            })?,
            up: call("LocalizeStatus"),
            down: nothing(),
        }),
        "blocks-as-json" => {
            let steps = blocks_as_json::create(store, &previous.unwrap_or_default())?;
            Ok(Created {
                snapshot: Some(steps.snapshot.to_json()?),
                up: call_blocks_as_json(&steps.before, &steps.after),
                down: nothing(),
            })
        }
        _ => Err(Error::internal(format!(
            "The migration {name} is for Postgres only."
        ))),
    }
}

pub async fn migrate_predefined(
    db: &dyn Database,
    ctx: &DbContext,
    store: &Store,
    context: Context<'_>,
    migration: PredefinedMigration,
) -> Result<()> {
    let (config, schema) = (&store.config, &store.schema);
    let only_for = |name: &str, database: &str| {
        Err(Error::internal(format!(
            "The migration {name} is for {database} only."
        )))
    };
    match migration {
        PredefinedMigration::BlocksAsJson { before, after } => {
            blocks_as_json::migrate(db, ctx, store, context, before, after).await
        }
        PredefinedMigration::LocalizeStatus => {
            localize_status::migrate(db, ctx, config, schema).await
        }
        PredefinedMigration::RowIds { plan } => row_ids::migrate(db, ctx, &plan).await,
        PredefinedMigration::SizesToVariants => {
            variants::migrate(db, ctx, config, schema, Direction::ToVariants).await
        }
        PredefinedMigration::VariantsToSizes => {
            variants::migrate(db, ctx, config, schema, Direction::ToSizes).await
        }
        PredefinedMigration::RelationshipsV2V3 => only_for("relationships-v2-v3", "Postgres"),
        PredefinedMigration::VersionsV1V2 => only_for("versions-v1-v2", "MongoDB"),
    }
}

async fn run(db: &dyn Database, ctx: &DbContext, statements: &[String]) -> Result<()> {
    if statements.is_empty() {
        return Ok(());
    }
    let script = ExecuteScript::new(statements.join("\n"));
    db.execute_script(ctx, script).await
}
