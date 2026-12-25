mod common;

use std::time::{Duration, Instant};

use cargohold::{
    Cms, Collection, Config, Document, Localization, array,
    db::{Create, DbContext, DeleteMany, DropDatabase, Execute, Find, UpdateMany},
    document, select, start, text,
};
use cargohold_db_postgres::{Postgres, postgres};
use common::{start_app, with_url};

fn config(db: Postgres) -> Config {
    let posts = Collection::new("posts")
        .field(text("title").localized())
        .field(select("tags", ["a", "b"]).has_many(true))
        .field(array("notes").field(text("note")));
    Config::new("secret", db)
        .localization(Localization::new(["en", "de"].map(Into::into), "en"))
        .collection(posts)
}

async fn create(cms: &Cms, title: &str) {
    let data = document! {
        "title": { "en": title },
        "tags": ["b"],
        "notes": [{ "id": "row", "note": "one" }],
    };
    let args = Create::new("posts", data);
    cms.db.create(&DbContext::default(), args).await.unwrap();
}

async fn posts(cms: &Cms) -> Vec<Document> {
    let args = Find::new("posts");
    cms.db.find(&DbContext::default(), args).await.unwrap().docs
}

#[test]
fn creates_the_database_when_it_is_missing() {
    with_url("missing_database", async |url, client| {
        let url = format!("{url}_new");
        let (_, name) = url.rsplit_once('/').unwrap();
        let drop = format!("drop database if exists {name} with (force)");
        client.batch_execute(&drop).await.unwrap();

        let refused = start(config(postgres(&url).create_database(false))).await;
        let message = refused.err().unwrap().to_string();
        assert!(message.contains("does not exist"), "{message}");

        let cms = start_app(config(postgres(&url))).await.unwrap();
        create(&cms, "first").await;
        assert_eq!(posts(&cms).await.len(), 1);
        client.batch_execute(&drop).await.unwrap();
    });
}

#[test]
fn keeps_its_tables_in_another_schema() {
    with_url("schema_name", async |url, _| {
        let setup = start_app(config(postgres(&url))).await.unwrap();
        let execute = async |sql: &str| {
            let args = Execute::new(sql);
            setup.db.execute(&DbContext::default(), args).await.unwrap()
        };
        create(&setup, "public").await;
        let db = postgres(&url).schema_name("cms");
        let cms = start_app(config(db)).await.unwrap();
        let ctx = DbContext::default();
        create(&cms, "own").await;
        let data = document! { "title": { "en": "changed", "de": "anders" }, "tags": ["a", "b"] };
        let updated = cms
            .db
            .update_many(&ctx, UpdateMany::new("posts", data))
            .await;
        assert_eq!(updated.unwrap().unwrap().len(), 1);
        let own = posts(&cms).await;
        assert_eq!(own.len(), 1);
        assert_eq!(
            own[0]["title"],
            cargohold::json!({ "en": "changed", "de": "anders" })
        );
        assert_eq!(own[0]["tags"], cargohold::json!(["a", "b"]));
        assert_eq!(posts(&setup).await[0]["title"]["en"], "public");
        assert_eq!(execute("select 1 from cms.posts").await.len(), 1);

        cms.db
            .delete_many(&ctx, DeleteMany::new("posts"))
            .await
            .unwrap();
        assert!(posts(&cms).await.is_empty());
        cms.db.drop_database(&ctx, DropDatabase).await.unwrap();
        assert_eq!(posts(&setup).await.len(), 1);
        let tables = "select 1 from pg_tables where schemaname = 'cms'";
        assert!(execute(tables).await.is_empty());
    });
}

#[test]
fn reads_from_replicas_apart_from_recent_writes() {
    with_url("read_replicas", async |url, client| {
        let replica = format!("{url}_replica");
        let (_, name) = replica.rsplit_once('/').unwrap();
        let drop = format!("drop database if exists {name} with (force)");
        client.batch_execute(&drop).await.unwrap();
        create(
            &start_app(config(postgres(&replica))).await.unwrap(),
            "replica",
        )
        .await;

        let interval = Duration::from_millis(500);
        let db = postgres(&url)
            .read_replica(&replica)
            .read_replicas_after_write_interval(interval);
        let cms = start_app(config(db)).await.unwrap();
        tokio::time::sleep(interval).await;
        assert_eq!(posts(&cms).await[0]["title"]["en"], "replica");
        create(&cms, "primary").await;
        assert_eq!(posts(&cms).await[0]["title"]["en"], "primary");
        tokio::time::sleep(interval).await;
        assert_eq!(posts(&cms).await[0]["title"]["en"], "replica");

        let transaction = cms.db.begin_transaction().await.unwrap();
        let ctx = DbContext {
            transaction: transaction.clone(),
            ..DbContext::default()
        };
        let found = cms.db.find(&ctx, Find::new("posts")).await.unwrap();
        assert_eq!(found.docs[0]["title"]["en"], "primary");
        cms.db
            .rollback_transaction(&transaction.unwrap())
            .await
            .unwrap();

        tokio::time::sleep(interval).await;
        client.batch_execute(&drop).await.unwrap();
        assert_eq!(posts(&cms).await[0]["title"]["en"], "primary");
    });
}

#[test]
fn closes_connections_that_have_nothing_to_do() {
    with_url("idle_connections", async |url, client| {
        let timeout = Duration::from_secs(2);
        let cms = start_app(config(postgres(&url).idle_timeout(timeout)))
            .await
            .unwrap();
        posts(&cms).await;
        let count = async || {
            let count = "select count(*) from pg_stat_activity
                where datname = $1 and backend_type = 'client backend'";
            let name = url.rsplit_once('/').unwrap().1;
            let row = client.query_one(count, &[&name]).await.unwrap();
            row.get::<_, i64>(0)
        };
        assert_eq!(count().await, 1);
        let start = Instant::now();
        while count().await > 0 {
            assert!(start.elapsed() < 10 * timeout);
            tokio::time::sleep(timeout / 10).await;
        }
        assert!(posts(&cms).await.is_empty());
    });
}

#[test]
fn passes_options_to_the_server() {
    with_url("server_options", async |url, _| {
        let url = format!("{url}?options=-c%20default_transaction_isolation%3Dserializable");
        let cms = start_app(config(postgres(url))).await.unwrap();
        let show = Execute::new("select current_setting('transaction_isolation') as level");
        let level = cms.db.execute(&DbContext::default(), show).await.unwrap();
        assert_eq!(level[0]["level"], "serializable");
    });
}
