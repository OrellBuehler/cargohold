use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use cargohold::{
    Cms, Collection, Config, Document, Req, Result, Sqlite, Start,
    db::{
        CreateMigration, CreatedMigration, DbContext, Execute, ExecuteScript, Migrate, Migration,
        Prompt, PushSchema,
    },
    document, migrate, migrate_down, migrate_fresh, migrate_refresh, migrate_reset, migrate_status,
    number, relationship, sanitize, start_with, text,
};
use folder::Folder;

#[path = "common/sqlite.rs"]
mod folder;

#[derive(Debug, Default)]
struct Answers {
    refuses: AtomicBool,
    renames: AtomicBool,
    questions: Mutex<Vec<String>>,
}

impl Prompt for Answers {
    fn confirm(&self, question: &str) -> Result<bool> {
        self.questions.lock().unwrap().push(question.into());
        Ok(!self.refuses.load(Ordering::Relaxed))
    }

    fn choose(&self, question: &str, _answers: &[String]) -> Result<usize> {
        self.questions.lock().unwrap().push(question.into());
        Ok(usize::from(self.renames.load(Ordering::Relaxed)))
    }
}

fn posts() -> Collection {
    Collection::new("posts")
        .authorship(false)
        .versions(false)
        .field(text("title"))
        .field(number("views").default_value(1))
        .field(relationship("parent", "posts"))
}

async fn develop(db: Sqlite, posts: Collection, prompt: Option<Arc<Answers>>) -> Result<Cms> {
    let push = PushSchema {
        prompt: prompt.map(|prompt| prompt as Arc<dyn Prompt>),
        ..PushSchema::default()
    };
    let config = Config::new("secret", db).collection(posts);
    start_with(config, Start::Development(push)).await
}

async fn rows(cms: &Cms, sql: &str) -> Vec<Document> {
    let ctx = DbContext::default();
    cms.db.execute(&ctx, Execute::new(sql)).await.unwrap()
}

async fn run(cms: &Cms, sql: &str) {
    let ctx = DbContext::default();
    let script = ExecuteScript::new(sql);
    cms.db.execute_script(&ctx, script).await.unwrap();
}

async fn push(cms: &Cms) -> Vec<String> {
    let ctx = DbContext::default();
    let pushed = cms.db.push_schema(&ctx, PushSchema::default()).await;
    pushed.unwrap().statements
}

async fn columns(cms: &Cms) -> Vec<String> {
    let columns = rows(cms, "select name from pragma_table_info('posts')").await;
    let columns = columns.iter().map(|row| row["name"].as_str().unwrap());
    columns.map(Into::into).collect()
}

async fn nothing(_: Req) -> Result<()> {
    Ok(())
}

#[tokio::test]
async fn development_changes_existing_tables() {
    let folder = Folder::new("development");
    let cms = develop(folder.sqlite(), posts(), None).await.unwrap();
    assert_eq!(push(&cms).await, Vec::<String>::new());
    run(
        &cms,
        "insert into posts (id, title) values (1, 'one'), (2, 'two');
         update posts set parent_id = 1;",
    )
    .await;
    let marker = "select name, batch from payload_migrations";
    let is_marked = [document! { "name": "dev", "batch": -1 }];
    assert_eq!(rows(&cms, marker).await, is_marked);
    cms.db.disconnect().await.unwrap();

    let longer = || posts().field(text("teaser"));
    let cms = develop(folder.sqlite(), longer(), None).await.unwrap();
    assert!(columns(&cms).await.contains(&"teaser".into()));
    assert_eq!(rows(&cms, marker).await, is_marked);
    run(&cms, "update posts set teaser = 'text'").await;
    cms.db.disconnect().await.unwrap();

    let error = develop(folder.sqlite(), posts(), None).await.unwrap_err();
    let warning = "You're about to delete teaser column in posts table with 2 items";
    assert!(error.to_string().contains(warning), "{error}");
    let answers = Arc::new(Answers::default());
    answers.refuses.store(true, Ordering::Relaxed);
    let refused = develop(folder.sqlite(), posts(), Some(answers.clone())).await;
    assert!(refused.is_err());
    assert_eq!(answers.questions.lock().unwrap().len(), 1);

    let answers = Some(Arc::new(Answers::default()));
    let cms = develop(folder.sqlite(), posts(), answers).await.unwrap();
    assert!(!columns(&cms).await.contains(&"teaser".into()));
    assert_eq!(
        rows(&cms, "select id, title, views, parent_id from posts").await,
        [
            document! { "id": 1, "title": "one", "views": 1, "parent_id": 1 },
            document! { "id": 2, "title": "two", "views": 1, "parent_id": 1 },
        ]
    );
}

#[tokio::test]
async fn development_asks_before_it_empties_a_table() {
    let folder = Folder::new("required");
    let cms = develop(folder.sqlite(), posts(), None).await.unwrap();
    run(&cms, "insert into posts (title) values ('one')").await;
    cms.db.disconnect().await.unwrap();

    let stricter = || posts().field(text("teaser").required());
    let error = develop(folder.sqlite(), stricter(), None).await;
    let warning = "You're about to add not-null teaser column without default value to posts \
                   table, which contains 1 items";
    let error = error.unwrap_err().to_string();
    assert!(error.contains(warning), "{error}");

    let answers = Some(Arc::new(Answers::default()));
    let cms = develop(folder.sqlite(), stricter(), answers).await.unwrap();
    assert!(rows(&cms, "select * from posts").await.is_empty());
    assert_eq!(push(&cms).await, Vec::<String>::new());
}

#[tokio::test]
async fn development_asks_before_it_renames() {
    let folder = Folder::new("rename");
    let longer = posts().field(text("teaser").index());
    let cms = develop(folder.sqlite(), longer, None).await.unwrap();
    run(&cms, "insert into posts (teaser) values ('one')").await;
    cms.db.disconnect().await.unwrap();

    let renamed = || posts().field(text("intro").index());
    let error = develop(folder.sqlite(), renamed(), None).await.unwrap_err();
    assert!(error.to_string().contains("in a terminal"), "{error}");

    let answers = Arc::new(Answers::default());
    answers.renames.store(true, Ordering::Relaxed);
    let cms = develop(folder.sqlite(), renamed(), Some(answers.clone())).await;
    let cms = cms.unwrap();
    assert_eq!(
        *answers.questions.lock().unwrap(),
        ["Is intro column in posts table created or renamed from another column?"]
    );
    assert_eq!(
        rows(&cms, "select intro from posts").await[0]["intro"],
        "one"
    );
    assert_eq!(push(&cms).await, Vec::<String>::new());
}

async fn create(folder: &Folder, posts: Collection, name: &str) -> CreatedMigration {
    let db = folder.sqlite().migration_dir(folder.0.join("migrations"));
    let config = Config::new("secret", db).collection(posts);
    let (config, db) = sanitize(config).await.unwrap();
    let args = CreateMigration {
        migration_name: Some(name.into()),
        ..CreateMigration::default()
    };
    db.create_migration(Arc::new(config), args).await.unwrap()
}

fn sql(created: &CreatedMigration) -> [String; 2] {
    let source = fs::read_to_string(created.path.as_ref().unwrap()).unwrap();
    let mut parts = source.split("r#\"").skip(1);
    [(); 2].map(|()| {
        let part = parts.next().unwrap().split("\"#").next();
        part.unwrap().trim().into()
    })
}

fn migration(created: &CreatedMigration, name: &str) -> Migration {
    let [up, down] = sql(created);
    let run = |sql: String| {
        move |req: Req| {
            let sql = sql.clone();
            async move { req.execute_script(sql).await }
        }
    };
    Migration::new(name, run(up), run(down))
}

async fn command(db: Sqlite, posts: Collection, list: Vec<Migration>) -> Cms {
    let config = Config::new("secret", db.migrations(list)).collection(posts);
    start_with(config, Start::Command).await.unwrap()
}

#[tokio::test]
async fn migrations_run_and_roll_back() {
    for transactions in [false, true] {
        let folder = Folder::new("run");
        let sqlite = || folder.sqlite().transactions(transactions);
        let first = create(&folder, posts(), "first").await;
        let again = create(&folder, posts(), "again").await;
        assert_eq!(again, CreatedMigration::default());
        let longer = || posts().field(text("teaser")).field(text("kind").required());
        let second = create(&folder, longer(), "second").await;
        let [up, down] = sql(&second);
        assert!(up.starts_with("PRAGMA foreign_keys=OFF;\nCREATE TABLE `__new_posts`"));
        assert_eq!(
            down,
            "ALTER TABLE `posts` DROP COLUMN `teaser`;\nALTER TABLE `posts` DROP COLUMN `kind`;"
        );

        let (one, two) = (migration(&first, "1_first"), migration(&second, "2_second"));
        let cms = command(sqlite(), posts(), vec![one.clone()]).await;
        let result = migrate(&cms, Migrate::default()).await.unwrap();
        assert_eq!((result.batch, result.migrated.len()), (Some(1), 1));
        assert_eq!(push(&cms).await, Vec::<String>::new());
        run(&cms, "delete from payload_migrations where batch = -1").await;
        cms.db.disconnect().await.unwrap();

        let cms = command(sqlite(), longer(), vec![one, two]).await;
        let result = migrate(&cms, Migrate::default()).await.unwrap();
        assert_eq!(
            (result.batch, result.migrated),
            (Some(2), vec!["2_second".into()])
        );
        assert_eq!(push(&cms).await, Vec::<String>::new());
        run(&cms, "delete from payload_migrations where batch = -1").await;
        let result = migrate(&cms, Migrate::default()).await.unwrap();
        assert_eq!((result.batch, result.migrated.len()), (None, 0));

        let result = migrate_down(&cms).await.unwrap();
        assert_eq!(
            (result.batch, result.rolled_back),
            (Some(2), vec!["2_second".into()])
        );
        assert!(!columns(&cms).await.contains(&"teaser".into()));
        migrate(&cms, Migrate::default()).await.unwrap();
        let result = migrate_refresh(&cms).await.unwrap();
        assert_eq!(result.rolled_back, ["2_second", "1_first"]);
        assert_eq!(result.migrated, ["1_first", "2_second"]);

        let forced = Migrate {
            force_accept_warning: true,
            prompt: None,
        };
        let result = migrate_fresh(&cms, forced).await.unwrap();
        assert_eq!(result.migrated.len(), 2);
        assert!(columns(&cms).await.contains(&"teaser".into()));
        let result = migrate_reset(&cms).await.unwrap();
        assert_eq!(result.rolled_back.len(), 2);
        assert_eq!(columns(&cms).await, Vec::<String>::new());
    }
}

#[tokio::test]
async fn a_failed_migration_leaves_nothing_behind() {
    for transactions in [false, true] {
        let folder = Folder::new("failed");
        let twice = async |req: Req| {
            req.execute_script("create table half (id int); create table half (id int);")
                .await
        };
        let list = vec![Migration::new("broken", twice, nothing)];
        let cms = command(folder.sqlite().transactions(transactions), posts(), list).await;
        let error = migrate(&cms, Migrate::default()).await.unwrap_err();
        assert!(error.to_string().contains("already exists"), "{error}");
        let tables = "select name from sqlite_master where name not like 'sqlite%'";
        assert_eq!(rows(&cms, tables).await, Vec::<Document>::new());
    }
}

#[tokio::test]
async fn migrations_run_when_production_starts() {
    let folder = Folder::new("production");
    let first = create(&folder, posts(), "first").await;
    for _ in 0..2 {
        let db = folder
            .sqlite()
            .migrations(vec![migration(&first, "first")])
            .migrate_on_start(true);
        let config = Config::new("secret", db).collection(posts());
        let cms = start_with(config, Start::Production).await.unwrap();
        assert!(migrate_status(&cms).await.unwrap()[0].ran);
        cms.db.disconnect().await.unwrap();
    }
}
