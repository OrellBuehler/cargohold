use std::{
    io::{BufRead, Write},
    sync::Arc,
};

use cargohold_contracts::{
    Clause, Database, DatabaseAdapter, Error, Result, SerializedError, TransactionId, Value, Where,
    db::{DbContext, Find, PushSchema},
    json, to_json,
};
use cargohold_db_mongodb::{
    is_write_conflict, mongodb,
    options::{Collation, CollationStrength},
};
use cargohold_db_postgres::postgres;
use cargohold_db_sqlite::sqlite;
use cargohold_sql::Dialect;
use serde::Deserialize;

use crate::{
    config::{config, options, texts},
    handlers::handler,
};

#[derive(Deserialize)]
struct Call {
    id: Value,
    method: String,
    #[serde(default)]
    args: Value,
    transaction: Option<Value>,
}

fn restrict(filter: &mut Where) {
    for clause in &mut filter.0 {
        match clause {
            Clause::And(filters) | Clause::Or(filters) => filters.iter_mut().for_each(restrict),
            Clause::Field(condition) => {
                for (_, value) in &mut condition.operators {
                    let readable = value
                        .as_object_mut()
                        .and_then(|value| value.remove("$readable"));
                    if let Some(readable) = readable {
                        condition.related_access = Some(readable.into());
                    }
                }
            }
            Clause::Invalid(_) => {}
        }
    }
}

macro_rules! dispatch {
    ($db:ident, $ctx:ident, $call:ident, $($name:literal => $method:ident,)+) => {
        match $call.method.as_str() {
            "find" => {
                let mut args: Find = serde_json::from_value($call.args)?;
                restrict(&mut args.filter);
                json!($db.find(&$ctx, args).await?)
            }
            $($name => {
                let args = serde_json::from_value($call.args)?;
                json!($db.$method(&$ctx, args).await?)
            })+
            "beginTransaction" => {
                json!($db.begin_transaction().await?.map(|id| id.as_str().to_string()))
            }
            "commitTransaction" | "rollbackTransaction" => {
                if let Some(id) = &$ctx.transaction {
                    if $call.method == "commitTransaction" {
                        $db.commit_transaction(id).await?;
                    } else {
                        $db.rollback_transaction(id).await?;
                    }
                }
                Value::Null
            }
            "pushSchema" => {
                json!($db.push_schema(&$ctx, PushSchema::default()).await?.statements)
            }
            method => return Err(Error::internal(format!("Unknown method {method}"))),
        }
    };
}

async fn answer(db: &dyn Database, call: Call) -> Result<Value> {
    let transaction = match &call.transaction {
        Some(Value::String(id)) => Some(TransactionId::from(id.as_str())),
        _ => None,
    };
    let ctx = DbContext {
        transaction,
        ..DbContext::default()
    };
    Ok(dispatch!(db, ctx, call,
        "count" => count,
        "countGlobalVersions" => count_global_versions,
        "countVersions" => count_versions,
        "create" => create,
        "createGlobal" => create_global,
        "createGlobalVersion" => create_global_version,
        "createVersion" => create_version,
        "deleteGlobalVersions" => delete_global_versions,
        "deleteMany" => delete_many,
        "deleteOne" => delete_one,
        "deleteVersions" => delete_versions,
        "execute" => execute,
        "executeScript" => execute_script,
        "findDistinct" => find_distinct,
        "findDocumentLocks" => find_document_locks,
        "findGlobal" => find_global,
        "findGlobalVersions" => find_global_versions,
        "findOne" => find_one,
        "findVersions" => find_versions,
        "queryDrafts" => query_drafts,
        "updateGlobal" => update_global,
        "updateGlobalVersion" => update_global_version,
        "updateJobs" => update_jobs,
        "updateMany" => update_many,
        "updateOne" => update_one,
        "updateVersion" => update_version,
        "upsert" => upsert,
    ))
}

async fn connect(first: &str) -> Result<Arc<dyn Database>> {
    let app: Value = serde_json::from_str(first)?;
    let url = std::env::var("DATABASE_URL")?;
    let config = Arc::new(config(&app["config"])?);
    let given = &app["adapter"];
    if given["name"] == "mongoose" {
        let is_on = |name: &str| given[name] == true;
        let mut adapter = mongodb(url)
            .allow_additional_keys(is_on("allowAdditionalKeys"))
            .allow_id_on_create(is_on("allowIDOnCreate"))
            .auto_pluralization(is_on("autoPluralization"))
            .big_int_ids(is_on("useBigIntForNumberIDs"))
            .clear_instead_of_drop(is_on("useAlternativeDropDatabase"))
            .ensure_indexes(true)
            .fallback_sort(!is_on("disableFallbackSort"))
            .index_hints(!is_on("disableIndexHints"))
            .join_aggregations(is_on("useJoinAggregations"))
            .transactions(is_on("hasTransactions"));
        if given["collation"].is_object() {
            let strength = given["collation"]["strength"].as_u64().unwrap_or(3);
            let strength = CollationStrength::try_from(strength as u32).ok();
            adapter =
                adapter.collation(Collation::builder().locale("en").strength(strength).build());
        }
        return adapter.connect(config).await;
    }
    let options = options(given)?;
    if options.dialect == Dialect::Sqlite {
        let adapter = sqlite(url)
            .id_type(options.id)
            .auto_increment(options.auto_increment)
            .allow_id_on_create(app["adapter"]["allowIDOnCreate"] == true)
            .blocks_as_json(options.blocks_as_json)
            .locales_suffix(options.locales_suffix)
            .relationships_suffix(options.relations_suffix)
            .versions_suffix(options.versions_suffix)
            .transactions(app["adapter"]["hasTransactions"] == true);
        return adapter.connect(config).await;
    }
    let mut adapter = postgres(url)
        .id_type(options.id)
        .allow_id_on_create(app["adapter"]["allowIDOnCreate"] == true)
        .blocks_as_json(options.blocks_as_json)
        .locales_suffix(options.locales_suffix)
        .relationships_suffix(options.relations_suffix)
        .versions_suffix(options.versions_suffix);
    if let Some(name) = options.schema_name {
        adapter = adapter.schema_name(name);
    }
    for extension in texts(&app["adapter"]["extensions"]) {
        adapter = adapter.extension(extension);
    }
    for name in texts(&app["adapter"]["operatorHandlers"]) {
        adapter = adapter.operator_handler(handler(&name)?);
    }
    adapter.connect(config).await
}

pub fn serve() -> Result<()> {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::exit(101);
    }));
    if std::env::var_os("STORAGE_CHECK_SQL").is_some() {
        tracing_subscriber::fmt()
            .with_max_level(tracing_subscriber::filter::LevelFilter::TRACE)
            .with_writer(std::io::stderr)
            .init();
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let mut lines = std::io::stdin().lock().lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    let db = runtime.block_on(connect(&first))?;
    for line in lines {
        let call: Call = serde_json::from_str(&line?)?;
        let db = db.clone();
        runtime.spawn(async move {
            let id = call.id.clone();
            let answer = match answer(&*db, call).await {
                Ok(result) => json!({ "id": id, "result": result }),
                Err(error) => json!({
                    "error": SerializedError::from(&error),
                    "id": id,
                    "isWriteConflict": is_write_conflict(&error),
                }),
            };
            let mut line = to_json(&answer).unwrap_or_default();
            line.push(b'\n');
            let _ = std::io::stdout().lock().write_all(&line);
        });
    }
    Ok(())
}
