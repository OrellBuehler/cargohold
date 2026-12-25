mod common;

use std::{
    io,
    sync::{Arc, Mutex},
};

use cargohold::{
    Cms, Collection, Config, Document, array,
    db::{Create, DbContext, DeleteMany, Find, FindOne, UpdateOne},
    document, field, number, text,
};
use cargohold_db_postgres::Postgres;
use common::{start_app, with_database};
use tracing_subscriber::filter::LevelFilter;

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend(text);
        Ok(text.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

async fn app(db: Postgres) -> Cms {
    let simple = Collection::new("simple")
        .versions(false)
        .field(text("text"))
        .field(number("number"));
    let posts = Collection::new("posts")
        .versions(false)
        .field(text("title"))
        .field(number("number"))
        .field(array("rows").field(text("text")));
    let config = Config::new("secret", db)
        .collection(simple)
        .collection(posts);
    start_app(config).await.unwrap()
}

async fn create(cms: &Cms, collection: &str, data: Document) -> Document {
    let args = Create::new(collection, data);
    cms.db.create(&DbContext::default(), args).await.unwrap()
}

async fn count(work: impl Future) -> usize {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(LevelFilter::TRACE)
        .with_writer(move || writer.clone());
    let guard = tracing::subscriber::set_default(subscriber.finish());
    work.await;
    drop(guard);
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    log.lines()
        .filter(|line| line.contains("cargohold_db_postgres::pool"))
        .count()
}

#[test]
fn needs_few_statements() {
    with_database("statements", async |db| {
        let cms = app(db).await;
        let ctx = DbContext::default();
        let update = async |collection: &str, data: Document, id: &cargohold::Value| {
            let args = UpdateOne {
                returning: !data.contains_key("rows"),
                ..UpdateOne::new(collection, data)
            };
            let args = args.filter(field("id").equals(id.clone()));
            cms.db.update_one(&ctx, args).await.unwrap()
        };

        let simple = create(&cms, "simple", document! { "text": "old", "number": 5 }).await;
        let statements = count(async {
            let updated = update("simple", document! { "text": "new" }, &simple["id"]).await;
            let updated = updated.unwrap();
            assert_eq!(
                (&updated["text"], &updated["number"]),
                (&"new".into(), &5.into())
            );
        });
        assert_eq!(statements.await, 1);

        let post = document! { "title": "old", "number": 5, "rows": [{ "id": "1", "text": "a" }] };
        let post = create(&cms, "posts", post).await;
        let statements = count(async {
            let updated = update("posts", document! { "title": "new" }, &post["id"]).await;
            let updated = updated.unwrap();
            assert_eq!(
                (&updated["title"], &updated["number"]),
                (&"new".into(), &5.into())
            );
        });
        assert!(statements.await <= 2);

        let push = document! { "rows": { "$push": { "id": "2", "text": "b" } } };
        let statements = count(update("posts", push, &post["id"]));
        assert_eq!(statements.await, 5);
        let args = FindOne::new("posts").filter(field("id").equals(post["id"].clone()));
        let found = cms.db.find_one(&ctx, args).await.unwrap().unwrap();
        assert_eq!(found["rows"][1]["text"], "b");

        for title in ["one", "two", "two"] {
            create(&cms, "posts", document! { "title": title }).await;
        }
        for (args, left) in [
            (
                DeleteMany::new("posts").filter(field("title").equals("two")),
                2,
            ),
            (DeleteMany::new("posts"), 0),
        ] {
            let statements = count(async { cms.db.delete_many(&ctx, args).await.unwrap() });
            assert_eq!(statements.await, 1);
            let posts = cms.db.find(&ctx, Find::new("posts")).await.unwrap();
            assert_eq!(posts.docs.len(), left);
        }
    });
}
