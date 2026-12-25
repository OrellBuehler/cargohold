use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use cargohold::{
    Cms, Collection, Config, Document, Postgres, Req, Result, Start,
    db::{
        CreateMigration, CreatedMigration, DbContext, Execute, ExecuteScript, Migrate, Migration,
        Prompt, PushSchema,
    },
    json, migrate, migrate_down, migrate_fresh, migrate_refresh, migrate_reset, migrate_status,
    number, postgres, relationship, sanitize, start_with, text,
};
use tokio_postgres::NoTls;

#[path = "migrations/mod.rs"]
mod migrations;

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

    fn choose(&self, question: &str, answers: &[String]) -> Result<usize> {
        self.questions.lock().unwrap().push(question.into());
        assert!(answers.len() > 1);
        Ok(usize::from(self.renames.load(Ordering::Relaxed)))
    }
}

async fn database(name: &str) -> String {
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

fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("cargohold-migrate-{name}"));
    let _ = fs::remove_dir_all(&directory);
    directory
}

fn posts() -> Collection {
    Collection::new("posts")
        .authorship(false)
        .versions(false)
        .field(text("title"))
        .field(number("views").default_value(1))
        .field(relationship("parent", "posts"))
}

fn config(db: Postgres, posts: Collection) -> Config {
    Config::new("secret", db).collection(posts)
}

async fn develop(url: &str, posts: Collection, prompt: Option<Arc<Answers>>) -> Result<Cms> {
    let push = PushSchema {
        prompt: prompt.map(|prompt| prompt as Arc<dyn Prompt>),
        ..PushSchema::default()
    };
    start_with(config(postgres(url), posts), Start::Development(push)).await
}

async fn rows(cms: &Cms, sql: &str) -> Vec<Document> {
    let ctx = DbContext::default();
    cms.db.execute(&ctx, Execute::new(sql)).await.unwrap()
}

async fn run(cms: &Cms, sql: &str) {
    let ctx = DbContext::default();
    cms.db
        .execute_script(&ctx, ExecuteScript::new(sql))
        .await
        .unwrap();
}

async fn push(cms: &Cms) -> Vec<String> {
    let ctx = DbContext::default();
    let pushed = cms.db.push_schema(&ctx, PushSchema::default()).await;
    pushed.unwrap().statements
}

async fn columns(cms: &Cms) -> Vec<String> {
    let columns = rows(
        cms,
        "select column_name as name from information_schema.columns
         where table_name = 'posts' order by ordinal_position",
    );
    let columns = columns.await.into_iter();
    columns
        .map(|row| row["name"].as_str().unwrap().into())
        .collect()
}

#[tokio::test]
async fn development_changes_existing_tables() {
    let url = database("development").await;
    let cms = develop(&url, posts(), None).await.unwrap();
    assert_eq!(push(&cms).await, Vec::<String>::new());
    run(&cms, "insert into posts (title) values ('one')").await;
    let keys = "select conname from pg_constraint where contype = 'f'
        and conrelid = 'posts'::regclass";
    assert_eq!(rows(&cms, keys).await.len(), 1);
    let marker = "select name, batch::int as batch from payload_migrations";
    assert_eq!(
        rows(&cms, marker).await,
        [json!({ "name": "dev", "batch": -1 })
            .as_object()
            .unwrap()
            .clone()]
    );

    let cms = develop(&url, posts().field(text("teaser")), None)
        .await
        .unwrap();
    assert!(columns(&cms).await.contains(&"teaser".into()));
    assert_eq!(rows(&cms, marker).await.len(), 1);

    let error = develop(&url, posts(), None).await.unwrap_err().to_string();
    assert!(error.contains("You're about to delete teaser column in posts table with 1 items"));
    assert!(columns(&cms).await.contains(&"teaser".into()));

    let answers = Arc::new(Answers::default());
    answers.refuses.store(true, Ordering::Relaxed);
    assert!(develop(&url, posts(), Some(answers.clone())).await.is_err());
    assert!(columns(&cms).await.contains(&"teaser".into()));
    assert_eq!(answers.questions.lock().unwrap().len(), 1);

    let answers = Arc::new(Answers::default());
    develop(&url, posts(), Some(answers)).await.unwrap();
    assert!(!columns(&cms).await.contains(&"teaser".into()));
}

#[tokio::test]
async fn development_asks_before_it_renames() {
    let url = database("rename").await;
    let cms = develop(&url, posts().field(text("teaser")), None)
        .await
        .unwrap();
    run(&cms, "insert into posts (teaser) values ('one')").await;
    let renamed = || posts().field(text("intro"));
    let error = develop(&url, renamed(), None).await.unwrap_err();
    assert!(error.to_string().contains("in a terminal"), "{error}");

    let answers = Arc::new(Answers::default());
    answers.renames.store(true, Ordering::Relaxed);
    let cms = develop(&url, renamed(), Some(answers.clone()))
        .await
        .unwrap();
    assert_eq!(
        *answers.questions.lock().unwrap(),
        ["Is intro column in posts table created or renamed from another column?"]
    );
    let intro = rows(&cms, "select intro from posts").await;
    assert_eq!(intro[0]["intro"], "one");
}

async fn create(url: &str, directory: &Path, posts: Collection, name: &str) -> CreatedMigration {
    let db = postgres(url).migration_dir(directory);
    let (config, db) = sanitize(config(db, posts)).await.unwrap();
    let args = CreateMigration {
        migration_name: Some(name.into()),
        ..CreateMigration::default()
    };
    db.create_migration(Arc::new(config), args).await.unwrap()
}

fn sql(created: &CreatedMigration) -> (String, String) {
    let source = fs::read_to_string(created.path.as_ref().unwrap()).unwrap();
    let mut parts = source.split("r#\"").skip(1);
    let mut part = || {
        parts
            .next()
            .unwrap()
            .split("\"#")
            .next()
            .unwrap()
            .to_string()
    };
    (part(), part())
}

fn migration(created: &CreatedMigration, name: &str) -> Migration {
    let (up, down) = sql(created);
    let run = |sql: String| {
        move |req: Req| {
            let sql = sql.clone();
            async move { req.execute_script(sql).await }
        }
    };
    Migration::new(name, run(up), run(down))
}

async fn nothing(_: Req) -> Result<()> {
    Ok(())
}

async fn command(url: &str, posts: Collection, list: Vec<Migration>) -> Cms {
    let db = postgres(url).migrations(list);
    start_with(config(db, posts), Start::Command).await.unwrap()
}

#[tokio::test]
async fn migrations_run_and_roll_back() {
    let url = database("run").await;
    let directory = directory("run");
    let first = create(&url, &directory, posts(), "first").await;
    let again = create(&url, &directory, posts(), "again").await;
    assert_eq!(again, CreatedMigration::default());
    let longer = || posts().field(text("teaser"));
    let second = create(&url, &directory, longer(), "second").await;
    assert_eq!(
        sql(&second).0.trim(),
        r#"ALTER TABLE "posts" ADD COLUMN "teaser" varchar;"#
    );
    assert_eq!(
        sql(&second).1.trim(),
        r#"ALTER TABLE "posts" DROP COLUMN "teaser";"#
    );
    let index = fs::read_to_string(directory.join("mod.rs")).unwrap();
    assert_eq!(index.matches("Migration::new(").count(), 2);

    let (one, two) = (migration(&first, "1_first"), migration(&second, "2_second"));
    let cms = command(&url, posts(), vec![one.clone()]).await;
    let result = migrate(&cms, Migrate::default()).await.unwrap();
    assert_eq!((result.batch, result.migrated.len()), (Some(1), 1));
    assert_eq!(push(&cms).await, Vec::<String>::new());
    run(&cms, "delete from payload_migrations where batch = -1").await;

    let cms = command(&url, longer(), vec![one, two]).await;
    let status = migrate_status(&cms).await.unwrap();
    assert_eq!(
        status.iter().map(|it| it.ran).collect::<Vec<_>>(),
        [true, false]
    );
    let result = migrate(&cms, Migrate::default()).await.unwrap();
    assert_eq!(
        (result.batch, result.migrated),
        (Some(2), vec!["2_second".into()])
    );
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
    assert!(columns(&cms).await.contains(&"teaser".into()));

    assert!(
        migrate_fresh(&cms, Migrate::default())
            .await
            .unwrap()
            .cancelled
    );
    let forced = Migrate {
        force_accept_warning: true,
        prompt: None,
    };
    let result = migrate_fresh(&cms, forced.clone()).await.unwrap();
    assert_eq!(result.migrated.len(), 2);

    push(&cms).await;
    let third = Migration::new("3_third", nothing, nothing);
    let mut list = cms.db.migrations().list.clone();
    list.push(third);
    let cms = command(&url, longer(), list).await;
    assert!(migrate(&cms, Migrate::default()).await.unwrap().cancelled);
    assert_eq!(migrate(&cms, forced).await.unwrap().migrated, ["3_third"]);

    let result = migrate_reset(&cms).await.unwrap();
    assert_eq!(result.rolled_back.len(), 3);
    assert_eq!(columns(&cms).await, Vec::<String>::new());
    fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn a_failed_migration_leaves_nothing_behind() {
    let url = database("failed").await;
    let twice = async |req: Req| {
        req.execute_script("create table half (id int); create table half (id int);")
            .await
    };
    let broken = Migration::new("broken", twice, nothing);
    let cms = command(&url, posts(), vec![broken]).await;
    let error = migrate(&cms, Migrate::default()).await.unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
    let tables = rows(
        &cms,
        "select tablename from pg_tables where schemaname = 'public'",
    )
    .await;
    assert_eq!(tables.len(), 0);
}

#[tokio::test]
async fn migrations_run_when_production_starts() {
    let url = database("production").await;
    let directory = directory("production");
    let first = create(&url, &directory, posts(), "first").await;
    let db = || {
        postgres(&url)
            .migrations(vec![migration(&first, "first")])
            .migrate_on_start(true)
    };
    let cms = start_with(config(db(), posts()), Start::Production)
        .await
        .unwrap();
    assert!(migrate_status(&cms).await.unwrap()[0].ran);
    start_with(config(db(), posts()), Start::Production)
        .await
        .unwrap();
    fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn development_leaves_tables_of_extensions_alone() {
    let url = database("extension").await;
    let cms = develop(&url, posts(), None).await.unwrap();
    run(&cms, "create extension if not exists pg_stat_statements").await;
    assert_eq!(push(&cms).await, Vec::<String>::new());
}

#[tokio::test]
async fn created_files_are_rust_modules() {
    let url = database("files").await;
    let directory = directory("files");
    let created = create(&url, &directory, posts(), "first").await;
    let known = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/migrations");
    let name = Path::new(created.path.as_ref().unwrap())
        .file_stem()
        .unwrap();
    let name = name.to_str().unwrap();
    if std::env::var("UPDATE_MIGRATIONS").is_ok() {
        for (from, to) in [("mod", "mod"), (name, "20251225_120000_first")] {
            let source = fs::read_to_string(directory.join(format!("{from}.rs"))).unwrap();
            let source = source.replace(name, "20251225_120000_first");
            fs::write(known.join(format!("{to}.rs")), source).unwrap();
        }
    }
    for (file, known_file) in [("mod", "mod"), (name, "20251225_120000_first")] {
        let source = fs::read_to_string(directory.join(format!("{file}.rs"))).unwrap();
        let known = fs::read_to_string(known.join(format!("{known_file}.rs"))).unwrap();
        assert_eq!(source.replace(name, "20251225_120000_first"), known);
    }
    let cms = command(&url, posts(), migrations::all()).await;
    let result = migrate(&cms, Migrate::default()).await.unwrap();
    assert_eq!(result.migrated, ["20251225_120000_first"]);
    assert_eq!(push(&cms).await, Vec::<String>::new());
    fs::remove_dir_all(directory).unwrap();
}
