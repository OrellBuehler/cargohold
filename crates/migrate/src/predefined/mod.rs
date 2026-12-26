pub(crate) mod blocks_as_json;
pub(crate) mod localize_status;
mod relations;
pub(crate) mod row_ids;
pub(crate) mod variants;

use cargohold_contracts::{
    Database, Error, Result,
    db::{DbContext, ExecuteScript, PredefinedMigration, Prompt},
};
use cargohold_sql::{Context, Store};
pub use row_ids::{Plan as RowIdPlan, plan as row_id_plan};
use variants::Direction;

use crate::{create::raw_string, snapshot::Snapshot};

pub const NAMES: [&str; 5] = [
    "blocks-as-json",
    "localize-status",
    "relationships-v2-v3",
    "row-ids",
    "sizes-to-variants",
];

pub enum Code {
    Script(Vec<String>),
    Predefined(String),
    Nothing(&'static str),
}

pub struct Created {
    pub snapshot: Option<String>,
    pub up: Code,
    pub down: Code,
}

pub fn named(names: &[&'static str], path: &str, is_file: bool) -> Result<Option<&'static str>> {
    let missing = |name: &str| Error::internal(format!("Canned migration {name} not found."));
    let known = |name: &str| names.iter().copied().find(|known| *known == name);
    if path.starts_with("@payloadcms/db-") {
        let name = path.splitn(3, '/').nth(2).unwrap_or_default();
        return known(name).map(Some).ok_or_else(|| missing(name));
    }
    if !is_file {
        return Ok(None);
    }
    known(path).map(Some).ok_or_else(|| missing(path))
}

pub fn needed<T>(name: &str, previous: Option<T>) -> Result<T> {
    previous.ok_or_else(|| {
        Error::internal(format!(
            "The migration {name} requires the snapshot of a previous migration that matches the \
             existing database. Copy the migrations of the existing app into the migration folder \
             first."
        ))
    })
}

pub fn call(migration: &str) -> Code {
    Code::Predefined(format!("PredefinedMigration::{migration}"))
}

pub fn call_row_ids(plan: Option<RowIdPlan>) -> Result<Code> {
    let Some(plan) = plan else {
        return Ok(Code::Nothing(
            "No legacy array or block row IDs need conversion.",
        ));
    };
    let plan = raw_string(&serde_json::to_string_pretty(&plan)?);
    Ok(call(&format!(
        "RowIds {{\n        plan: {plan}\n        .into(),\n    }}"
    )))
}

pub fn call_blocks_as_json(before: &str, after: &str) -> Code {
    let (before, after) = (raw_string(before), raw_string(after));
    call(&format!(
        "BlocksAsJson {{\n        before: {before}\n        .into(),\n        after: {after}\n        .into(),\n    }}"
    ))
}

pub fn create(
    name: &str,
    store: &Store,
    previous: Option<Snapshot>,
    prompt: Option<&dyn Prompt>,
) -> Result<Created> {
    let (config, schema) = (&store.config, &store.schema);
    let renewed = |snapshot: Snapshot, before: &Snapshot| {
        let mut snapshot = snapshot;
        snapshot.renew(before)?;
        Ok::<_, Error>(Some(snapshot.to_json()?))
    };
    match name {
        "row-ids" => {
            let before = needed(name, previous)?;
            let after = Snapshot::of(schema, &before)?;
            let (snapshot, plan) = row_ids::plan(&before, &after, schema.options.id)?;
            Ok(Created {
                snapshot: renewed(snapshot, &before)?,
                up: call_row_ids(plan)?,
                down: Code::Nothing(""),
            })
        }
        "sizes-to-variants" => {
            let snapshot = match previous {
                Some(before) => {
                    let plan = variants::plan(config, schema, Direction::ToVariants);
                    renewed(variants::renamed(&before, &plan)?, &before)?
                }
                None => None,
            };
            Ok(Created {
                snapshot,
                up: call("SizesToVariants"),
                down: call("VariantsToSizes"),
            })
        }
        "localize-status" => {
            let snapshot = match previous {
                Some(before) => {
                    let mut after = before.clone();
                    localize_status::localize(&mut after, config, schema)?;
                    renewed(after, &before)?
                }
                None => None,
            };
            Ok(Created {
                snapshot,
                up: call("LocalizeStatus"),
                down: Code::Nothing(""),
            })
        }
        "relationships-v2-v3" => {
            let before = needed(name, previous)?;
            let after = Snapshot::of(schema, &before)?;
            let script = relations::create(&before, &after, schema, &store.layout, prompt)?;
            Ok(Created {
                snapshot: Some(after.to_json()?),
                up: Code::Script(script),
                down: Code::Nothing(""),
            })
        }
        _ => {
            let steps = blocks_as_json::create(store, &previous.unwrap_or_default())?;
            Ok(Created {
                up: call_blocks_as_json(&steps.before, &steps.after),
                snapshot: Some(steps.snapshot.to_json()?),
                down: Code::Nothing(""),
            })
        }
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
    match migration {
        PredefinedMigration::BlocksAsJson { before, after } => {
            db.execute_script(ctx, ExecuteScript::new(before)).await?;
            blocks_as_json::copy(store, context).await?;
            db.execute_script(ctx, ExecuteScript::new(after)).await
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
        PredefinedMigration::RelationshipsV2V3 => Err(Error::internal(
            "Create this migration for Postgres with migrate:create --file relationships-v2-v3. \
             It then holds the SQL.",
        )),
        PredefinedMigration::VersionsV1V2 => Err(Error::internal(
            "The migration versions-v1-v2 is for MongoDB only.",
        )),
    }
}
