use std::time::Instant;

use cargohold_contracts::{
    Cms, DocumentExt, Error, Req, RequestOptions, Result, Value,
    db::{
        Create, DbContext, DeleteMany, DropDatabase, Find, Migrate, Migration, MigrationResult,
        MigrationStatus,
    },
    document, field,
};
use tracing::{error, info};

const COLLECTION: &str = "payload-migrations";
const DEV: i64 = -1;

struct Ran {
    name: String,
    batch: Option<i64>,
}

fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

async fn ran(cms: &Cms) -> Result<Vec<Ran>> {
    let ctx = DbContext::default();
    if !cms.db.has_migrations_table(&ctx).await? {
        return Ok(Vec::new());
    }
    let find = Find::new(COLLECTION).pagination(false);
    let docs = cms.db.find(&ctx, find).await?.docs;
    let mut ran: Vec<_> = docs
        .iter()
        .map(|doc| Ran {
            name: doc.text("name").unwrap_or_default().into(),
            batch: doc.get("batch").and_then(Value::as_i64),
        })
        .collect();
    ran.sort_by(|a, b| (b.batch, &b.name).cmp(&(a.batch, &a.name)));
    Ok(ran)
}

fn last_batch(ran: &[Ran]) -> i64 {
    ran.iter()
        .filter_map(|migration| migration.batch)
        .max()
        .unwrap_or(0)
        .max(0)
}

fn find<'a>(cms: &'a Cms, name: &str) -> Result<&'a Migration> {
    let mut list = cms.db.migrations().list.iter();
    list.find(|migration| migration.name == name)
        .ok_or_else(|| Error::internal(format!("Migration {name} not found locally.")))
}

fn failed(name: &str, error: Error) -> Error {
    error!("Error running migration {name}. {error}");
    error
}

async fn up(cms: &Cms, migration: &Migration, batch: i64) -> Result<()> {
    let name = &migration.name;
    let start = Instant::now();
    info!("Migrating: {name}");
    let work = async |req: Req| {
        migration.up.call(req.clone()).await?;
        let data = document! { "name": name.clone(), "batch": batch };
        let create = Create::new(COLLECTION, data).returning(false);
        req.cms.db.create(&context(&req), create).await?;
        Ok(())
    };
    let req = cms.request(RequestOptions::default());
    let result = req.transaction(work).await;
    result.map_err(|error| failed(name, error))?;
    info!("Migrated:  {name} ({}ms)", start.elapsed().as_millis());
    Ok(())
}

async fn down(cms: &Cms, migration: &Migration) -> Result<()> {
    let name = &migration.name;
    let start = Instant::now();
    info!("Migrating down: {name}");
    let work = async |req: Req| {
        migration.down.call(req.clone()).await?;
        let ctx = context(&req);
        if req.cms.db.has_migrations_table(&ctx).await? {
            let delete = DeleteMany::new(COLLECTION).filter(field("name").equals(name.clone()));
            req.cms.db.delete_many(&ctx, delete).await?;
        }
        Ok(())
    };
    let req = cms.request(RequestOptions::default());
    let result = req.transaction(work).await;
    result.map_err(|error| failed(name, error))?;
    info!("Migrated down:  {name} ({}ms)", start.elapsed().as_millis());
    Ok(())
}

async fn roll_back(cms: &Cms, names: &[String]) -> Result<()> {
    let migrations = names.iter().map(|name| find(cms, name));
    for migration in migrations.collect::<Result<Vec<_>>>()? {
        down(cms, migration).await?;
    }
    Ok(())
}

fn confirm(args: &Migrate, question: &str) -> Result<bool> {
    match &args.prompt {
        _ if args.force_accept_warning => Ok(true),
        Some(prompt) => prompt.confirm(question),
        None => Ok(false),
    }
}

fn cancelled() -> MigrationResult {
    MigrationResult {
        cancelled: true,
        ..MigrationResult::default()
    }
}

pub async fn migrate(cms: &Cms, args: Migrate) -> Result<MigrationResult> {
    let list = &cms.db.migrations().list;
    if list.is_empty() {
        info!("No migrations to run.");
        return Ok(MigrationResult::default());
    }
    let ran = ran(cms).await?;
    if ran.iter().any(|migration| migration.batch == Some(DEV))
        && !confirm(
            &args,
            "It looks like you've run Cargohold in dev mode, meaning you've dynamically pushed \
             changes to your database.\n\nIf you'd like to run migrations, data loss will occur. \
             Would you like to proceed?",
        )?
    {
        return Ok(cancelled());
    }
    let batch = last_batch(&ran) + 1;
    let mut migrated = Vec::new();
    for migration in list {
        if !ran.iter().any(|ran| ran.name == migration.name) {
            up(cms, migration, batch).await?;
            migrated.push(migration.name.clone());
        }
    }
    Ok(MigrationResult {
        batch: (!migrated.is_empty()).then_some(batch),
        migrated,
        ..MigrationResult::default()
    })
}

pub async fn migrate_down(cms: &Cms) -> Result<MigrationResult> {
    let ran = ran(cms).await?;
    let batch = last_batch(&ran);
    let latest = ran.into_iter().filter(|ran| ran.batch == Some(batch));
    let latest: Vec<_> = latest.map(|ran| ran.name).collect();
    if latest.is_empty() {
        info!("No migrations to rollback.");
        return Ok(MigrationResult::default());
    }
    info!(
        "Rolling back batch {batch} consisting of {} migration(s).",
        latest.len()
    );
    roll_back(cms, &latest).await?;
    Ok(MigrationResult {
        batch: Some(batch),
        rolled_back: latest,
        ..MigrationResult::default()
    })
}

async fn all_down(cms: &Cms) -> Result<Vec<String>> {
    let ran = ran(cms).await?;
    let ran = ran.into_iter().filter(|ran| ran.batch != Some(DEV));
    let names: Vec<_> = ran.map(|ran| ran.name).collect();
    if names.is_empty() {
        info!("No migrations to rollback.");
    }
    roll_back(cms, &names).await?;
    Ok(names)
}

async fn all_up(cms: &Cms) -> Result<Vec<String>> {
    let list = &cms.db.migrations().list;
    for migration in list {
        up(cms, migration, 1).await?;
    }
    Ok(list
        .iter()
        .map(|migration| migration.name.clone())
        .collect())
}

pub async fn migrate_refresh(cms: &Cms) -> Result<MigrationResult> {
    let rolled_back = all_down(cms).await?;
    if rolled_back.is_empty() {
        return Ok(MigrationResult::default());
    }
    Ok(MigrationResult {
        batch: Some(1),
        migrated: all_up(cms).await?,
        rolled_back,
        ..MigrationResult::default()
    })
}

pub async fn migrate_reset(cms: &Cms) -> Result<MigrationResult> {
    let rolled_back = all_down(cms).await?;
    let ctx = DbContext::default();
    if !rolled_back.is_empty() && cms.db.has_migrations_table(&ctx).await? {
        let delete = DeleteMany::new(COLLECTION).filter(field("batch").equals(DEV));
        cms.db.delete_many(&ctx, delete).await?;
    }
    Ok(MigrationResult {
        rolled_back,
        ..MigrationResult::default()
    })
}

pub async fn migrate_fresh(cms: &Cms, args: Migrate) -> Result<MigrationResult> {
    if !confirm(
        &args,
        "WARNING: This will drop your database and run all migrations. Are you sure you want to \
         proceed?",
    )? {
        return Ok(cancelled());
    }
    info!("Dropping database.");
    cms.db
        .drop_database(&DbContext::default(), DropDatabase)
        .await?;
    Ok(MigrationResult {
        batch: Some(1),
        migrated: all_up(cms).await?,
        ..MigrationResult::default()
    })
}

pub async fn migrate_status(cms: &Cms) -> Result<Vec<MigrationStatus>> {
    let ran = ran(cms).await?;
    let list = &cms.db.migrations().list;
    if list.is_empty() {
        info!("No migrations found.");
    }
    let status = list.iter().map(|migration| {
        let ran = ran.iter().find(|ran| ran.name == migration.name);
        MigrationStatus {
            batch: ran.and_then(|ran| ran.batch),
            name: migration.name.clone(),
            ran: ran.is_some(),
        }
    });
    Ok(status.collect())
}
