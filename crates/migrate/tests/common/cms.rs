use std::{fs, path::PathBuf};

use cargohold::{
    Cms, Document, Req, Result,
    db::{DbContext, Execute, ExecuteScript, PushSchema},
};
use tokio_postgres::NoTls;

pub async fn database(name: &str) -> String {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
    tokio::spawn(connection);
    let database = format!("cargohold_migrate_{name}");
    for statement in ["drop database if exists", "create database"] {
        let sql = format!("{statement} {database}");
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
    let ctx = DbContext::default();
    cms.db.execute(&ctx, Execute::new(sql)).await.unwrap()
}

pub async fn run(cms: &Cms, sql: &str) {
    let ctx = DbContext::default();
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
