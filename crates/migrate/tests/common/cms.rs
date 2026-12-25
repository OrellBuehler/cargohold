use std::{cell::Cell, fs, path::PathBuf};

use cargohold::{
    Cms, Document, Postgres, Req, Result,
    db::{DbContext, Execute, ExecuteScript, PushSchema},
};
use tokio_postgres::NoTls;

thread_local! {
    static SCHEMA: Cell<Option<&'static str>> = const { Cell::new(None) };
}

pub async fn in_each_schema(test: impl AsyncFn()) {
    for schema in [None, Some("cms")] {
        SCHEMA.set(schema);
        test().await;
    }
}

pub fn schema() -> &'static str {
    SCHEMA.get().unwrap_or("public")
}

pub fn table(name: &str) -> String {
    match SCHEMA.get() {
        Some(schema) => format!("\"{schema}\".\"{name}\""),
        None => format!("\"{name}\""),
    }
}

pub fn postgres(url: &str) -> Postgres {
    let db = cargohold::postgres(url);
    match SCHEMA.get() {
        Some(schema) => db.schema_name(schema),
        None => db,
    }
}

pub async fn database(name: &str) -> String {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
    tokio::spawn(connection);
    let database = format!("cargohold_migrate_{name}");
    for sql in [
        format!("drop database if exists {database} with (force)"),
        format!("create database {database}"),
    ] {
        client.batch_execute(&sql).await.unwrap();
    }
    let (server, _) = url.rsplit_once('/').unwrap();
    format!("{server}/{database}")
}

pub fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("cargohold-migrate-{name}"));
    let _ = fs::remove_dir_all(&directory);
    directory
}

pub async fn rows(cms: &Cms, sql: &str) -> Vec<Document> {
    let transaction = cms.db.begin_transaction().await.unwrap();
    let ctx = DbContext {
        transaction: transaction.clone(),
        ..DbContext::default()
    };
    let path = ExecuteScript::new(format!("set local search_path to {}", schema()));
    cms.db.execute_script(&ctx, path).await.unwrap();
    let rows = cms.db.execute(&ctx, Execute::new(sql)).await.unwrap();
    cms.db
        .commit_transaction(&transaction.unwrap())
        .await
        .unwrap();
    rows
}

pub async fn run(cms: &Cms, sql: &str) {
    let ctx = DbContext::default();
    let sql = format!(
        "set search_path to {};\n{sql};\nreset search_path;",
        schema()
    );
    cms.db
        .execute_script(&ctx, ExecuteScript::new(sql))
        .await
        .unwrap();
}

pub async fn push(cms: &Cms) -> Vec<String> {
    let ctx = DbContext::default();
    let pushed = cms.db.push_schema(&ctx, PushSchema::default()).await;
    pushed.unwrap().statements
}

pub async fn nothing(_: Req) -> Result<()> {
    Ok(())
}
