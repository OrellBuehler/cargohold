#![allow(dead_code)]

use cargohold::{Cms, Config, Result, Start, db::PushSchema, postgres, start_with};
use cargohold_db_postgres::Postgres;
use tokio_postgres::{Client, NoTls};

pub fn with_url<F: Future<Output = ()>>(name: &str, test: impl FnOnce(String, Client) -> F) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let connect = async || {
            let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
            tokio::spawn(connection);
            client
        };
        let client = connect().await;
        let database = format!("cargohold_storage_{name}");
        for statement in ["drop database if exists", "create database"] {
            let statement = format!("{statement} {database}");
            client.batch_execute(&statement).await.unwrap();
        }
        let (server, _) = url.rsplit_once('/').unwrap();
        test(format!("{server}/{database}"), connect().await).await;
        let statement = format!("drop database {database} with (force)");
        client.batch_execute(&statement).await.unwrap();
    });
}

pub fn with_database<F: Future<Output = ()>>(name: &str, test: impl FnOnce(Postgres) -> F) {
    with_url(name, async |url, _| test(postgres(url)).await);
}

pub async fn start_app(config: Config) -> Result<Cms> {
    start_with(config, Start::Development(PushSchema::default())).await
}
