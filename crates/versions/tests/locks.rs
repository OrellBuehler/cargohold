use cargohold::{
    BeforeChangeArgs, Cms, Collection, Config, Create, DatabaseAdapter, Delete, DeleteById,
    Document, DocumentExt, DocumentLocks, Find, FindGlobal, Global, Id, LocalApi, Memory, Start,
    Update, UpdateById, UpdateGlobal, User, Value,
    db::{self, DbContext, PushSchema},
    document, field, json, postgres, relationship, start, start_with, text,
};
use tokio_postgres::NoTls;

const LOCKS: &str = "payload-locked-documents";
const DATABASE: &str = "cargohold_test_versions_locks";
const STALE: &str = "2026-01-01T00:00:00.000Z";

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn posts() -> Collection {
    Collection::new("posts").field(text("title"))
}

fn menu() -> Global {
    Global::new("menu").field(text("title"))
}

fn locks() -> Collection {
    Collection::new(LOCKS)
        .versions(false)
        .field(relationship("document", ["posts"]))
        .field(text("globalSlug"))
        .field(relationship("user", ["users"]))
}

fn config(database: impl DatabaseAdapter + 'static, posts: Collection, menu: Global) -> Config {
    Config::new("secret", database)
        .collection(Collection::new("users").auth(true))
        .collection(posts)
        .collection(locks())
        .global(menu)
}

async fn cms(posts: Collection, menu: Global) -> Cms {
    start(config(Memory, posts, menu)).await.unwrap()
}

async fn create(cms: &Cms, title: &str) -> Id {
    let args = Create::new("posts", document! { "title": title }).override_access(true);
    cms.create(args).await.unwrap().id().unwrap()
}

async fn lock(cms: &Cms, target: Document, updated_at: &str) {
    let mut data = document! {
        "user": { "relationTo": "users", "value": 7 },
        "createdAt": STALE,
        "updatedAt": updated_at,
    };
    data.extend(target);
    let args = db::Create::new(LOCKS, data);
    cms.db.create(&DbContext::default(), args).await.unwrap();
}

async fn lock_post(cms: &Cms, id: &Id, updated_at: &str) {
    let document = json!({ "relationTo": "posts", "value": id });
    lock(cms, document! { "document": document }, updated_at).await;
}

async fn count_locks(cms: &Cms) -> usize {
    let args = Find::new(LOCKS).override_access(true);
    cms.find(args).await.unwrap().docs.len()
}

async fn titles(cms: &Cms) -> Vec<Value> {
    let args = Find::new("posts").override_access(true).sort("id");
    let page = cms.find(args).await.unwrap();
    page.docs.iter().map(|doc| doc["title"].clone()).collect()
}

fn seconds_ago(seconds: i64) -> String {
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
    cargohold::js_date_string(i64::try_from(now).unwrap() - seconds * 1000)
}

#[test]
fn an_old_lock_does_not_count() {
    run(async {
        let cms = cms(posts(), menu()).await;
        let id = create(&cms, "a").await;
        let user = || User::new("users", document! { "id": 8 });
        let update = |title| {
            UpdateById::new("posts", id.clone(), document! { "title": title })
                .override_access(true)
                .override_lock(false)
                .user(user())
        };
        lock_post(&cms, &id, &seconds_ago(290)).await;
        let error = cms.update_by_id(update("b")).await.unwrap_err();
        assert!(error.is("Locked"));
        assert_eq!(count_locks(&cms).await, 1);
        let context = DbContext::default();
        cms.db
            .delete_many(&context, db::DeleteMany::new(LOCKS))
            .await
            .unwrap();

        lock_post(&cms, &id, &seconds_ago(310)).await;
        cms.update_by_id(update("b")).await.unwrap();
        assert_eq!(titles(&cms).await, ["b"]);
        assert_eq!(count_locks(&cms).await, 0);

        lock_post(&cms, &id, &seconds_ago(310)).await;
        let many = Update::new("posts", document! { "title": "c" })
            .filter(field("id").exists(true))
            .override_access(true)
            .override_lock(false);
        let result = cms.update(many.user(user())).await.unwrap();
        assert!(result.errors.is_empty());
        assert_eq!(titles(&cms).await, ["c"]);
        assert_eq!(count_locks(&cms).await, 0);

        lock_post(&cms, &id, &seconds_ago(310)).await;
        let delete = DeleteById::new("posts", id.clone())
            .override_access(true)
            .override_lock(false);
        cms.delete_by_id(delete.user(user())).await.unwrap();
        assert!(titles(&cms).await.is_empty());
        assert_eq!(count_locks(&cms).await, 0);
    });
}

#[test]
fn a_collection_decides_how_long_a_lock_counts() {
    run(async {
        let locked = |duration| DocumentLocks { duration };
        let posts = posts().lock_documents(locked(20));
        let menu = menu().lock_documents(locked(20));
        let cms = cms(posts, menu).await;
        let id = create(&cms, "a").await;
        let of_menu = || document! { "globalSlug": "menu" };
        let update = || {
            UpdateGlobal::new("menu", document! { "title": "b" })
                .override_access(true)
                .override_lock(false)
        };
        let delete = || {
            Delete::new("posts")
                .filter(field("id").exists(true))
                .override_access(true)
                .override_lock(false)
        };

        lock_post(&cms, &id, &seconds_ago(10)).await;
        lock(&cms, of_menu(), &seconds_ago(10)).await;
        assert!(cms.update_global(update()).await.unwrap_err().is("Locked"));
        let find = FindGlobal::new("menu").override_access(true);
        let found = cms.find_global(find).await.unwrap().unwrap();
        assert!(!found.contains_key("title"));
        assert_eq!(cms.delete(delete()).await.unwrap().errors.len(), 1);
        let context = DbContext::default();
        cms.db
            .delete_many(&context, db::DeleteMany::new(LOCKS))
            .await
            .unwrap();

        lock_post(&cms, &id, &seconds_ago(30)).await;
        lock(&cms, of_menu(), &seconds_ago(30)).await;
        assert_eq!(cms.update_global(update()).await.unwrap()["title"], "b");
        assert_eq!(cms.delete(delete()).await.unwrap().docs.len(), 1);
        assert_eq!(count_locks(&cms).await, 0);
    });
}

#[test]
fn a_hook_saves_another_document_on_the_only_connection() {
    run(async {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
        let (server, _) = url.rsplit_once('/').unwrap();
        let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
        tokio::spawn(connection);
        for statement in ["drop database if exists", "create database"] {
            let statement = format!("{statement} {DATABASE}");
            client.batch_execute(&statement).await.unwrap();
        }
        let posts = posts().before_change(async |args: BeforeChangeArgs| {
            if args
                .original_doc
                .is_some_and(|doc| doc.text("title") == Some("a"))
            {
                let update = UpdateById::new("posts", 2, document! { "title": "changed" })
                    .override_access(true)
                    .override_lock(false)
                    .req(&args.req);
                args.req.cms.update_by_id(update).await?;
            }
            Ok::<_, cargohold::Error>(None::<Document>)
        });
        let database = postgres(format!("{server}/{DATABASE}")).max_connections(1);
        let config = config(database, posts, menu());
        let mode = Start::Development(PushSchema::default());
        let cms = start_with(config, mode).await.unwrap();
        for title in ["a", "b"] {
            create(&cms, title).await;
        }
        let update = UpdateById::new("posts", 1, document! { "title": "saved" })
            .override_access(true)
            .override_lock(false);
        cms.update_by_id(update).await.unwrap();
        assert_eq!(titles(&cms).await, ["saved", "changed"]);
        let statement = format!("drop database {DATABASE} with (force)");
        client.batch_execute(&statement).await.unwrap();
    });
}
