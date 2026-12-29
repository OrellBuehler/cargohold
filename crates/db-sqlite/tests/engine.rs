use std::{path::PathBuf, sync::Arc, time::Duration};

use cargohold_contracts::{Value, json};
use cargohold_db_sqlite::{Connection, Engine, Statement};

struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("cargohold-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        Self(directory)
    }

    async fn open(&self) -> Engine {
        let url = format!("file:{}/test.db", self.0.display());
        Engine::open(&url, Duration::from_secs(5)).await.unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sql(text: &str) -> Statement {
    Statement::new(text, Vec::new())
}

async fn first(connection: &Connection, text: &str) -> Value {
    let rows = connection.run(vec![sql(text)], false).await.unwrap();
    rows[0][0].clone()
}

async fn with_items(name: &str) -> (File, Engine) {
    let file = File::new(name);
    let engine = file.open().await;
    let connection = engine.get().await.unwrap();
    let schema = "create table `Items` (id integer primary key autoincrement not null, n numeric, title text);
        create unique index items_title_idx on `Items` (title);
        create table parts (item_id integer references `Items`(id) on delete cascade);";
    connection.run_script(schema.into(), false).await.unwrap();
    (file, engine)
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_values_in_a_file() {
    let (file, engine) = with_items("values").await;
    let connection = engine.get().await.unwrap();
    let insert = "insert into `Items` (n, title) values (?1, ?2), (?3, ?4) returning json_array(id, n, title)";
    let binds = vec![Some("1.5"), Some("ö \"x\""), Some("7"), None];
    let rows = connection
        .run(vec![Statement::new(insert, binds)], false)
        .await
        .unwrap();
    assert_eq!(rows, [[json!([1, 1.5, "ö \"x\""]), json!([2, 7, null])]]);
    drop(connection);
    engine.close().await.unwrap();
    assert!(engine.get().await.is_err());

    let engine = file.open().await;
    let connection = engine.get().await.unwrap();
    let statement = Statement::typed(
        "select id, n > ?1 as big from `Items` where n > 0",
        &[json!(2)],
    );
    let result = connection.query(statement, false).await.unwrap();
    assert_eq!(
        json!(result.rows),
        json!([{"id": 1, "big": 0}, {"id": 2, "big": 1}])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_what_older_versions_of_turso_got_wrong() {
    let (_file, engine) = with_items("wrong").await;
    let connection = engine.get().await.unwrap();
    let script = "insert into `Items` (title) values ('a'), ('b');
        insert into parts values (1), (1), (1), (2), (2), (2);";
    connection.run_script(script.into(), false).await.unwrap();
    let nested = "select json_group_array(json(rows)) from (select (select json_group_array(item_id)
        from (select item_id from parts where item_id = \"Items\".id limit ?1)) as rows from \"Items\")";
    let rows = connection
        .run(vec![Statement::new(nested, vec![Some("4")])], false)
        .await;
    assert_eq!(rows.unwrap(), [[json!([[1, 1, 1], [2, 2, 2]])]]);
    let delete = sql("delete from \"Items\" where \"Items\".\"id\" = 1");
    connection.run(vec![delete], false).await.unwrap();
    assert_eq!(
        first(&connection, "select count(*) from parts").await,
        json!(3)
    );
    let name = "select json_quote(name) from sqlite_master where name like 'items'";
    assert_eq!(first(&connection, name).await, json!("Items"));
}

#[tokio::test(flavor = "multi_thread")]
async fn names_the_column_that_must_be_unique() {
    let (_file, engine) = with_items("unique").await;
    let connection = engine.get().await.unwrap();
    let insert = sql("insert into `Items` (title) values ('a')");
    connection.run(vec![insert.clone()], false).await.unwrap();
    let failure = connection.run(vec![insert], false).await.unwrap_err();
    let unique = failure.unique.unwrap();
    assert_eq!(unique.constraint.as_deref(), Some("title_idx"));
    let missing = sql("insert into parts values (9)");
    let failure = connection.run(vec![missing], false).await.unwrap_err();
    assert!(failure.unique.is_none());
    assert_eq!(failure.error.message, "FOREIGN KEY constraint failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_only_committed_transactions() {
    let (_file, engine) = with_items("transactions").await;
    let insert = |title: &str| {
        vec![sql(&format!(
            "insert into `Items` (title) values ('{title}')"
        ))]
    };
    let (kept, undone, left) = (
        engine.get().await.unwrap(),
        engine.get().await.unwrap(),
        engine.get().await.unwrap(),
    );
    kept.run(insert("a"), true).await.unwrap();
    kept.run(insert("a"), true).await.unwrap_err();
    kept.run(insert("b"), true).await.unwrap();
    assert_eq!(
        first(&undone, "select count(*) from `Items`").await,
        json!(0)
    );
    kept.commit().await.unwrap();
    undone.run(insert("c"), true).await.unwrap();
    undone.rollback().await.unwrap();
    left.run(insert("d"), true).await.unwrap();
    drop(left);
    let titles = "select json_group_array(title) from `Items`";
    assert_eq!(first(&undone, titles).await, json!(["a", "b"]));
    undone.run(insert("e"), true).await.unwrap();
    undone.run_script("rollback".into(), true).await.unwrap();
    undone.run(insert("f"), true).await.unwrap_err();
    undone.commit().await.unwrap_err();
    assert_eq!(first(&undone, titles).await, json!(["a", "b"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn lets_writes_take_turns() {
    let (_file, engine) = with_items("turns").await;
    let engine = Arc::new(engine);
    let writes = (0..40).map(|number| {
        let engine = engine.clone();
        tokio::spawn(async move {
            let connection = engine.get().await.unwrap();
            let statements = vec![
                sql("begin"),
                sql(&format!("insert into `Items` (n) values ({number})")),
                sql("insert into parts select max(id) from `Items`"),
                sql("commit"),
            ];
            connection.run(statements, false).await.unwrap();
            first(&connection, "select count(*) from `Items`").await
        })
    });
    for write in writes.collect::<Vec<_>>() {
        write.await.unwrap();
    }
    let connection = engine.get().await.unwrap();
    let parts = "select count(distinct item_id) from parts";
    assert_eq!(first(&connection, parts).await, json!(40));
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_up_when_another_write_never_ends() {
    let (file, engine) = with_items("locked").await;
    drop(engine);
    let url = format!("{}/test.db", file.0.display());
    let engine = Engine::open(&url, Duration::from_millis(50)).await.unwrap();
    let (slow, other) = (engine.get().await.unwrap(), engine.get().await.unwrap());
    let insert = || vec![sql("insert into parts values (null)")];
    slow.run(insert(), true).await.unwrap();
    let failure = other.run(insert(), false).await.unwrap_err();
    assert_eq!(
        failure.error.message,
        "The database is locked by another write"
    );
    drop(slow);
    other.run(insert(), false).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ends_the_transaction_of_a_dropped_request() {
    let (_file, engine) = with_items("dropped").await;
    let connection = engine.get().await.unwrap();
    let statements = (0..2000).map(|_| sql("insert into parts values (null)"));
    let run = connection.run(statements.collect(), true);
    let _ = tokio::time::timeout(Duration::from_millis(1), run).await;
    drop(connection);
    let connection = engine.get().await.unwrap();
    connection
        .run(vec![sql("insert into parts values (null)")], false)
        .await
        .unwrap();
    assert_eq!(
        first(&connection, "select count(*) from parts").await,
        json!(1)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sees_new_tables_on_every_connection() {
    let (_file, engine) = with_items("tables").await;
    let (one, two) = (engine.get().await.unwrap(), engine.get().await.unwrap());
    first(&two, "select count(*) from parts").await;
    one.run_script("alter table parts add column note text default 'x'; insert into parts (item_id) values (null)".into(), false).await.unwrap();
    assert_eq!(
        first(&two, "select json_array(note) from parts").await,
        json!(["x"])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_c_extensions_and_unknown_addresses() {
    let engine = Engine::open(":memory:", Duration::ZERO).await.unwrap();
    let connection = engine.get().await.unwrap();
    let load = connection
        .run(vec![sql("select load_extension('x')")], false)
        .await;
    let message = &load.unwrap_err().error.message;
    assert!(
        message.contains("extension loading is disabled"),
        "{message}"
    );
    for url in ["libsql://example.com", "file:x.db?mode=ro", "file:"] {
        assert!(Engine::open(url, Duration::ZERO).await.is_err(), "{url}");
    }
}
