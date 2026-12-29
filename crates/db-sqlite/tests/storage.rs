use std::path::PathBuf;

use cargohold::{
    Block, Cms, Collection, Config, Document, DocumentExt, Error, IdColumn, LocalApi, Localization,
    Req, RequestOptions, Sqlite, Start, UpdateById, Value, Where, array, blocks, checkbox, date,
    db::{
        Create, DbContext, DeleteMany, Execute, Find, PushSchema, Query, Reset, UpdateJobs,
        UpdateMany,
    },
    document, field, json, number, relationship, select, sqlite, start_with, text,
};

struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let directory = format!("cargohold-storage-{name}-{}", std::process::id());
        let directory = std::env::temp_dir().join(directory);
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        Self(directory)
    }

    fn sqlite(&self) -> Sqlite {
        sqlite(format!("file:{}/test.db", self.0.display()))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn start(config: Config) -> Cms {
    let mode = Start::Development(PushSchema::default());
    start_with(config, mode).await.unwrap()
}

fn posts() -> Collection {
    Collection::new("posts")
        .versions(false)
        .field(text("title"))
        .field(relationship("parent", "posts"))
}

async fn app(db: Sqlite) -> Cms {
    start(Config::new("secret", db).collection(posts())).await
}

async fn create(cms: &Cms, ctx: &DbContext, collection: &str, data: Document) -> Value {
    let created = cms.db.create(ctx, Create::new(collection, data)).await;
    created.unwrap()["id"].clone()
}

async fn all(cms: &Cms, collection: &str) -> Vec<Document> {
    let ctx = DbContext::default();
    let found = cms.db.find(&ctx, Find::new(collection)).await;
    found.unwrap().docs
}

fn texts(rows: &Value, name: &str) -> Vec<String> {
    let rows = rows.as_array().unwrap().iter();
    rows.map(|row| row[name].as_str().unwrap().into()).collect()
}

#[tokio::test]
async fn undoes_everything_when_one_step_fails() {
    for (transactions, left) in [(true, 0), (false, 1)] {
        let file = File::new("one-step-fails");
        let cms = app(file.sqlite().transactions(transactions)).await;
        let req: Req = cms.request(RequestOptions::default());
        let work = req.transaction(|req| async move {
            let ctx = DbContext {
                transaction: req.transaction.clone(),
                ..DbContext::default()
            };
            create(&req.cms, &ctx, "posts", document! { "title": "first" }).await;
            Err::<(), _>(Error::internal("the second step failed"))
        });
        assert!(work.await.is_err());
        assert_eq!(all(&cms, "posts").await.len(), left);
    }
}

#[tokio::test]
async fn keeps_a_database_in_memory() {
    let ctx = DbContext::default();
    for transactions in [false, true] {
        let cms = app(sqlite(":memory:").transactions(transactions)).await;
        let other = app(sqlite("file::memory:").transactions(transactions)).await;
        create(&cms, &ctx, "posts", document! { "title": "one" }).await;
        assert_eq!(all(&cms, "posts").await[0]["title"], "one");
        assert!(all(&other, "posts").await.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lets_many_requests_write_at_the_same_time() {
    for transactions in [false, true] {
        let file = File::new("many-writes");
        let cms = app(file.sqlite().transactions(transactions)).await;
        let writes = (0..40).map(|number| {
            let cms = cms.clone();
            tokio::spawn(async move {
                let post = document! { "title": format!("post {number}") };
                let args = cargohold::Create::new("posts", post).override_access(true);
                let created = cms.create(args).await.unwrap();
                let post = document! { "parent": created["id"].clone() };
                let args = UpdateById::new("posts", created.id().unwrap(), post);
                cms.update_by_id(args.override_access(true)).await.unwrap();
                all(&cms, "posts").await.len()
            })
        });
        let writes: Vec<_> = writes.collect();
        for write in writes {
            assert!(write.await.unwrap() > 0);
        }
        let posts = Find::new("posts").pagination(false);
        let posts = cms.db.find(&DbContext::default(), posts).await.unwrap();
        assert_eq!(posts.docs.len(), 40);
        assert!(posts.docs.iter().all(|post| post["parent"] == post["id"]));
    }
}

#[tokio::test]
async fn starts_ids_again_only_after_a_reset() {
    let ctx = DbContext::default();
    for (auto_increment, next) in [(true, 3), (false, 1)] {
        let file = File::new("ids");
        let cms = app(file.sqlite().auto_increment(auto_increment)).await;
        for id in [1, 2] {
            assert_eq!(create(&cms, &ctx, "posts", document! {}).await, id);
        }
        let everything = DeleteMany::new("posts");
        cms.db.delete_many(&ctx, everything).await.unwrap();
        assert_eq!(create(&cms, &ctx, "posts", document! {}).await, next);
        cms.db.reset(&ctx, Reset).await.unwrap();
        assert_eq!(create(&cms, &ctx, "posts", document! {}).await, 1);
    }
}

#[tokio::test]
async fn stores_documents_with_uuids() {
    let ctx = DbContext::default();
    for (column, version) in [(IdColumn::Uuid, "4"), (IdColumn::UuidV7, "7")] {
        let file = File::new("uuids");
        let cms = app(file.sqlite().id_type(column)).await;
        let parent = create(&cms, &ctx, "posts", document! { "title": "one" }).await;
        let id = parent.as_str().unwrap();
        assert_eq!((id.len(), &id[14..15]), (36, version));
        let post = document! { "parent": parent.clone() };
        let child = create(&cms, &ctx, "posts", post).await;
        let posts = all(&cms, "posts").await;
        let child = posts.iter().find(|post| post["id"] == child).unwrap();
        assert_eq!(child["parent"], parent);
    }
}

#[tokio::test]
async fn appends_rows_to_many_documents() {
    let file = File::new("appends");
    let posts = Collection::new("posts")
        .versions(false)
        .field(text("title"))
        .field(array("notes").field(text("note")));
    let cms = start(Config::new("secret", file.sqlite()).collection(posts)).await;
    let ctx = DbContext::default();
    for note in ["first", "second"] {
        let notes = json!([{ "id": "1", "note": note }]);
        create(
            &cms,
            &ctx,
            "posts",
            document! { "title": "old", "notes": notes },
        )
        .await;
    }
    let added = json!({ "$push": { "id": "2", "note": "added" } });
    let args = UpdateMany::new("posts", document! { "title": "new", "notes": added });
    let updated = cms.db.update_many(&ctx, args).await.unwrap().unwrap();
    for posts in [updated, all(&cms, "posts").await] {
        let notes = posts.iter().map(|post| texts(&post["notes"], "note"));
        let mut notes: Vec<_> = notes.collect();
        notes.sort();
        assert_eq!(notes, [["first", "added"], ["second", "added"]]);
        assert!(posts.iter().all(|post| post["title"] == "new"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn claims_jobs_once_and_appends_to_their_log() {
    let file = File::new("claims");
    let jobs = Collection::new("payload-jobs")
        .versions(false)
        .field(text("processingToken"))
        .field(date("processingUntil"))
        .field(array("log").field(text("state")));
    let cms = start(Config::new("secret", file.sqlite()).collection(jobs)).await;
    let ctx = DbContext::default();
    let log = json!([{ "id": "1", "state": "failed" }]);
    create(&cms, &ctx, "payload-jobs", document! { "log": log }).await;
    let claims = ["a", "b", "c"].map(|token| {
        let until = "2999-01-01T00:00:00.000Z";
        let data = document! { "processingToken": token, "processingUntil": until };
        let db = cms.db.clone();
        tokio::spawn(async move {
            let ctx = DbContext::default();
            let jobs = db.update_jobs(&ctx, UpdateJobs::new(data)).await;
            jobs.unwrap().unwrap().len()
        })
    });
    let mut claimed = 0;
    for claim in claims {
        claimed += claim.await.unwrap();
    }
    assert_eq!(claimed, 1);

    let log = json!({ "$push": { "id": "2", "state": "succeeded" } });
    let args = UpdateJobs::new(document! { "log": log });
    let jobs = cms.db.update_jobs(&ctx, args).await.unwrap().unwrap();
    for jobs in [jobs, all(&cms, "payload-jobs").await] {
        assert_eq!(texts(&jobs[0]["log"], "state"), ["failed", "succeeded"]);
        assert!(jobs[0]["processingToken"].is_string());
    }
}

#[tokio::test]
async fn stores_blocks_as_json() {
    let file = File::new("json");
    let note = || Block::new("note").field(text("text"));
    let posts = Collection::new("posts")
        .versions(false)
        .field(blocks("blocks").block(note()))
        .field(blocks("translated").block(note()).localized());
    let config = Config::new("secret", file.sqlite().blocks_as_json(true))
        .localization(Localization::new(["en", "es"].map(Into::into), "en"))
        .collection(posts);
    let cms = start(config).await;
    let blocks = |text: &str| json!([{ "blockType": "note", "text": text }]);
    let post = document! { "blocks": blocks("one"), "translated": blocks("text") };
    let args = cargohold::Create::new("posts", post).override_access(true);
    let created = cms.create(args).await.unwrap();
    let post = document! { "blocks": blocks("two"), "translated": blocks("texto") };
    let args = UpdateById::new("posts", created.id().unwrap(), post)
        .locale("es")
        .override_access(true);
    cms.update_by_id(args).await.unwrap();
    let post = &all(&cms, "posts").await[0];
    assert_eq!(post["blocks"][0]["text"], "two");
    assert_eq!(post["translated"]["en"][0]["text"], "text");
    assert_eq!(post["translated"]["es"][0]["text"], "texto");
    let tables = "select name from sqlite_master where name like '%blocks%'";
    let ctx = DbContext::default();
    let tables = cms.db.execute(&ctx, Execute::new(tables)).await;
    assert!(tables.unwrap().is_empty());
}

#[tokio::test]
async fn keeps_every_digit_of_numbers() {
    let file = File::new("numbers");
    let numbers = Collection::new("numbers")
        .versions(false)
        .field(number("id"))
        .field(number("one"))
        .field(number("many").has_many(true))
        .field(json("data"))
        .field(relationship("parent", "numbers"));
    let cms = start(Config::new("secret", file.sqlite()).collection(numbers)).await;
    let ctx = DbContext::default();
    let values = [
        0.1 + 0.2,
        1_000_000_000_000_000.5,
        123_456_789.123_456_79,
        -1.0 / 3.0,
        7.0 / 3e40,
        2e60 / 3.0,
    ];
    let mut parent = Value::Null;
    for value in values {
        let data = document! {
            "id": value, "one": value, "many": [value, 2.5], "data": { "value": value },
            "parent": parent,
        };
        parent = create(&cms, &ctx, "numbers", data.clone()).await;
        assert_eq!(parent, json!(value));
        let stored = all(&cms, "numbers").await;
        let stored = stored.iter().find(|stored| stored["id"] == parent).unwrap();
        for name in ["one", "many", "data", "parent"] {
            assert_eq!(stored[name], data[name], "{name}");
        }
    }
}

#[tokio::test]
async fn compares_with_infinity() {
    let file = File::new("infinity");
    let numbers = Collection::new("numbers")
        .versions(false)
        .field(number("one"))
        .field(number("many").has_many(true));
    let cms = start(Config::new("secret", file.sqlite()).collection(numbers)).await;
    let ctx = DbContext::default();
    let data = document! { "one": -1, "many": [2.5] };
    create(&cms, &ctx, "numbers", data).await;
    for name in ["one", "many"] {
        for (operator, value, count) in [
            ("less_than", "Infinity", 1),
            ("less_than_equal", "1e999", 1),
            ("greater_than", "-Infinity", 1),
            ("greater_than", "Infinity", 0),
            ("less_than", "-Infinity", 0),
            ("equals", "Infinity", 0),
            ("not_equals", "Infinity", 1),
        ] {
            let filter = Where::from(json!({ name: { operator: value } }));
            let found = cms.db.find(&ctx, Find::new("numbers").filter(filter)).await;
            let found = found.unwrap().docs.len();
            assert_eq!(found, count, "{name} {operator} {value}");
        }
    }
}

#[tokio::test]
async fn keeps_text_in_json_and_lists_in_text() {
    let file = File::new("texts");
    let notes = Collection::new("notes")
        .versions(false)
        .field(text("title"))
        .field(json("data"));
    let cms = start(Config::new("secret", file.sqlite()).collection(notes)).await;
    let ctx = DbContext::default();
    for data in [
        json!("0"),
        json!(r#"{"a":1}"#),
        json!("text"),
        json!({ "a": ["0"] }),
    ] {
        create(
            &cms,
            &ctx,
            "notes",
            document! { "title": ["a\"b", 1], "data": data.clone() },
        )
        .await;
        let stored = all(&cms, "notes").await;
        let stored = stored.iter().find(|stored| stored["data"] == data).unwrap();
        assert_eq!(stored["title"], r#"["a\"b",1]"#);
    }
}

#[tokio::test]
async fn reads_dates_like_javascript() {
    let file = File::new("dates");
    let events = Collection::new("events").versions(false).field(date("on"));
    let cms = start(Config::new("secret", file.sqlite()).collection(events)).await;
    let ctx = DbContext::default();
    for (sent, read) in [
        (json!("1"), "2001-01-01T00:00:00.000Z"),
        (json!("2020-01-01"), "2020-01-01T00:00:00.000Z"),
        (json!("2020-01-01T10:20"), "2020-01-01T10:20:00.000Z"),
        (
            json!("2020-01-01T10:20:30.5+02:00"),
            "2020-01-01T08:20:30.500Z",
        ),
        (json!(0), "1970-01-01T00:00:00.000Z"),
    ] {
        let data = document! { "on": sent };
        let created = cms.db.create(&ctx, Create::new("events", data)).await;
        assert_eq!(created.unwrap()["on"], read);
    }
    let empty = Create::new("events", document! { "on": "" });
    let created = cms.db.create(&ctx, empty).await.unwrap();
    assert!(created.get("on").is_none_or(Value::is_null));
}

#[tokio::test]
async fn compares_like_payload() {
    let file = File::new("comparisons");
    let posts = Collection::new("posts")
        .versions(false)
        .field(number("count"))
        .field(date("on"))
        .field(select("status", ["draft", "ready"]))
        .field(relationship("parent", "posts"));
    let cms = start(Config::new("secret", file.sqlite()).collection(posts)).await;
    let ctx = DbContext::default();
    let day = "2020-01-01T00:00:00.000Z";
    let data = document! { "count": 12, "on": day, "status": "ready" };
    let first = create(&cms, &ctx, "posts", data).await;
    let data = document! { "count": 2, "status": "draft", "parent": first };
    create(&cms, &ctx, "posts", data).await;
    create(&cms, &ctx, "posts", document! {}).await;
    for (name, operator, value, count) in [
        ("count", "contains", "2.0", 2),
        ("count", "contains", "%", 0),
        ("count", "not_like", "2", 2),
        ("on", "contains", "2020", 1),
        ("on", "contains", "-1", 0),
        ("on", "not_like", "2021", 1),
        ("status", "greater_than", "e", 1),
        ("status", "less_than_equal", "z", 2),
        ("parent", "not_like", "1", 2),
    ] {
        let filter = Where::from(json!({ name: { operator: value } }));
        let found = cms.db.find(&ctx, Find::new("posts").filter(filter)).await;
        let found = found.unwrap().docs.len();
        assert_eq!(found, count, "{name} {operator} {value}");
    }
}

#[tokio::test]
async fn stores_true_as_the_first_document() {
    let file = File::new("true");
    let pages = Collection::new("pages")
        .versions(false)
        .field(number("count"))
        .field(relationship("parent", "pages"))
        .field(relationship("related", "pages").has_many(true));
    let cms = start(Config::new("secret", file.sqlite()).collection(pages)).await;
    let ctx = DbContext::default();
    create(&cms, &ctx, "pages", document! {}).await;
    let data = document! { "count": true, "parent": true, "related": [true, false] };
    create(&cms, &ctx, "pages", data).await;
    let found = all(&cms, "pages").await;
    let page = found.iter().find(|page| page["id"] == 2).unwrap();
    assert_eq!(page["parent"], 1);
    assert_eq!(page["related"], json!([1]));
    assert_eq!(page["count"], json!(null));
}

#[tokio::test]
async fn stores_checkboxes_like_javascript() {
    let file = File::new("checkboxes");
    let pages = Collection::new("pages")
        .versions(false)
        .field(checkbox("on"));
    let cms = start(Config::new("secret", file.sqlite()).collection(pages)).await;
    let ctx = DbContext::default();
    for (value, stored) in [
        (json!("xxx"), json!(true)),
        (json!("0"), json!(true)),
        (json!(2), json!(true)),
        (json!([]), json!(true)),
        (json!({}), json!(true)),
        (json!(""), json!(false)),
        (json!(0), json!(false)),
        (json!(null), json!(null)),
    ] {
        let data = document! { "on": value.clone() };
        let created = cms.db.create(&ctx, Create::new("pages", data)).await;
        assert_eq!(created.unwrap()["on"], stored, "{value}");
        let on = Where::from(json!({ "on": { "equals": true } }));
        let found = cms.db.find(&ctx, Find::new("pages").filter(on)).await;
        assert_eq!(
            found.unwrap().docs.len(),
            usize::from(stored == true),
            "{value}"
        );
        let all = DeleteMany::new("pages");
        cms.db.delete_many(&ctx, all).await.unwrap();
    }
    let sql = "insert into pages (\"on\") values ('xxx')";
    cms.db.execute(&ctx, Execute::new(sql)).await.unwrap();
    assert_eq!(all(&cms, "pages").await[0]["on"], false);
}

#[tokio::test]
async fn finds_by_very_many_conditions() {
    let file = File::new("conditions");
    let cms = app(file.sqlite()).await;
    let ctx = DbContext::default();
    create(&cms, &ctx, "posts", document! { "title": "title 1999" }).await;
    let titles = (0..2000).map(|index| format!("title {index}"));
    let conditions: Vec<_> = titles.map(|title| field("title").equals(title)).collect();
    let found = async |filter: Where| {
        let find = Find::new("posts").filter(filter);
        cms.db.find(&ctx, find).await.unwrap().docs.len()
    };
    assert_eq!(found(Where::any_of(conditions.clone())).await, 1);
    assert_eq!(found(Where::all_of(conditions)).await, 0);
}

#[tokio::test]
async fn a_transaction_that_was_rolled_back_early_is_an_error() {
    let cms = app(sqlite(":memory:").transactions(true)).await;
    let lost = Error::lost_transaction().message.clone();
    let req: Req = cms.request(RequestOptions::default());
    let work = req.transaction(|req| async move {
        let id = req.transaction.clone().unwrap();
        let ctx = DbContext {
            transaction: Some(id.clone()),
            ..DbContext::default()
        };
        create(&req.cms, &ctx, "posts", document! { "title": "first" }).await;
        req.cms.rollback_transaction(&id).await?;
        let second = Create::new("posts", document! { "title": "second" });
        Ok(req.cms.db.create(&ctx, second).await.unwrap_err())
    });
    assert_eq!(work.await.unwrap_err().message, lost);
    assert!(all(&cms, "posts").await.is_empty());

    let id = cms.db.begin_transaction().await.unwrap().unwrap();
    cms.db.rollback_transaction(&id).await.unwrap();
    cms.db.rollback_transaction(&id).await.unwrap();
    let error = cms.db.commit_transaction(&id).await.unwrap_err();
    assert_eq!(error.message, lost);
}

#[tokio::test]
async fn runs_any_statement_and_counts_rows() {
    let file = File::new("query");
    let cms = app(file.sqlite()).await;
    let ctx = DbContext::default();
    let script = "create table items (id integer primary key, name text unique not null, \
                  amount integer check (amount < 100), parent integer references items (id)); \
                  insert into items (name, amount) values ('a', 1), ('b', 2), ('c', 3)";
    let req = cms.request(RequestOptions::default());
    req.execute_script(script).await.unwrap();
    for (sql, params, rows, count) in [
        (
            "-- it's first\nselect id, name from items where id > $2 or name = $1 order by id",
            vec![json!("a"), json!(2)],
            json!([{ "id": 1, "name": "a" }, { "id": 3, "name": "c" }]),
            2,
        ),
        (
            "select '$1' as a, ?2 as b, ?1 as c",
            vec![json!(1), json!("x")],
            json!([{ "a": "$1", "b": "x", "c": 1 }]),
            1,
        ),
        (
            "with x as (select 1 as id) update items set amount = 9 \
             where id in (select id from x) returning id",
            vec![],
            json!([{ "id": 1 }]),
            1,
        ),
        ("update items set amount = 5", vec![], json!([]), 3),
        ("select id from items where false", vec![], json!([]), 0),
        ("create table others (id)", vec![], json!([]), 0),
        ("delete from items where id > 1", vec![], json!([]), 2),
    ] {
        let query = Query::new(sql).params(params);
        let result = cms.db.query(&ctx, query).await.unwrap();
        assert_eq!(json!(result.rows), rows, "{sql}");
        assert_eq!(result.row_count, count, "{sql}");
    }
    for (sql, code) in [
        (
            "insert into items (name) values ('a')",
            "SQLITE_CONSTRAINT_UNIQUE",
        ),
        (
            "insert into items (id, name) values (1, 'z')",
            "SQLITE_CONSTRAINT_PRIMARYKEY",
        ),
        (
            "insert into items (amount) values (1)",
            "SQLITE_CONSTRAINT_NOTNULL",
        ),
        ("update items set amount = 100", "SQLITE_CONSTRAINT_CHECK"),
        (
            "update items set parent = 99",
            "SQLITE_CONSTRAINT_FOREIGNKEY",
        ),
        ("selec 1", "SQLITE_ERROR"),
    ] {
        let error = cms.db.query(&ctx, Query::new(sql)).await.unwrap_err();
        let error = error.database_error().unwrap();
        assert_eq!(error.code, code, "{error}");
        if code == "SQLITE_CONSTRAINT_UNIQUE" {
            assert_eq!(error.message, "UNIQUE constraint failed: items.name");
            assert_eq!(error.table.as_deref(), Some("items"));
        }
    }
}
