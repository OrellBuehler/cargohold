mod common;

use std::{env, fs, sync::Arc};

use cargohold::{
    Config, Database, Result, Value,
    db::{DbContext, ExecuteScript},
    postgres, sanitize,
};
use cargohold_migrate::{Plan, Snapshot, read};
use common::{InTurn, without_changes_of_renamed};

async fn connect(url: &str) -> Arc<dyn Database> {
    let (config, db) = sanitize(Config::new("secret", postgres(url)))
        .await
        .unwrap();
    db.connect(Arc::new(config)).await.unwrap()
}

async fn run(db: &dyn Database, sql: &str) -> Result<()> {
    db.execute_script(&DbContext::default(), ExecuteScript::new(sql))
        .await
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().unwrap().iter();
    texts.map(|text| text.as_str().unwrap().into()).collect()
}

#[tokio::test]
async fn pushes_the_same_changes_as_drizzle_kit() {
    let Ok(file) = env::var("DRIZZLE_KIT_CASES") else {
        return;
    };
    let db = connect(&env::var("DATABASE_URL").unwrap()).await;
    let db = db.as_ref();
    let ctx = DbContext::default();
    let (mut same, mut failed) = (0, 0);
    let mut problems = Vec::new();
    for line in fs::read_to_string(file).unwrap().lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        run(
            db,
            "drop schema if exists public cascade; create schema public;",
        )
        .await
        .unwrap();
        run(db, case["setup"].as_str().unwrap()).await.unwrap();
        let after = Snapshot::from_json(&case["after"].to_string()).unwrap();
        let plan = async || {
            let before = read(db, &ctx, "public").await?;
            let prompt = InTurn::default();
            Plan::new(db, &ctx, before, after.clone(), Some(&prompt)).await
        };
        let ours = plan().await.unwrap();
        let theirs = texts(&case["statements"]);
        let warnings = texts(&case["warnings"]);
        let is_needless = |sql: &str| {
            let dropped = sql.strip_suffix(" DISABLE ROW LEVEL SECURITY;");
            let dropped = dropped.map(|sql| sql.replace("ALTER", "DROP") + " CASCADE;");
            sql.contains(" SET DEFAULT ")
                || dropped.is_some_and(|sql| ours.statements.contains(&sql))
        };
        let mut theirs: Vec<_> = theirs
            .iter()
            .filter(|sql| ours.statements.contains(*sql) || !is_needless(sql))
            .collect();
        let is_added = |warning: &&String| {
            ["the view", "the policy", "row level"]
                .iter()
                .any(|part| warning.contains(part))
        };
        let shared = ours.warnings.iter().filter(|warning| !is_added(warning));
        let mut statements = without_changes_of_renamed(&ours.statements);
        statements.sort();
        theirs.sort();
        if statements != theirs || !shared.eq(&warnings) {
            problems.push(format!(
                "--- {}, ours\n{}\n{}\n--- drizzle-kit\n{}\n{}\n",
                case["seed"],
                ours.statements.join("\n"),
                ours.warnings.join("\n"),
                texts(&case["statements"]).join("\n"),
                warnings.join("\n"),
            ));
            continue;
        }
        same += 1;
        if ours.apply(db, &ctx).await.is_err() {
            failed += 1;
            continue;
        }
        let again = plan().await.unwrap().statements;
        if !again.is_empty() {
            problems.push(format!(
                "--- {}, not finished\n{}\n--- after\n{}\n",
                case["seed"],
                again.join("\n"),
                ours.statements.join("\n"),
            ));
        }
    }
    println!("{same} the same, {failed} of them refused by the database");
    problems.sort_by_key(String::len);
    for problem in problems.iter().take(5) {
        println!("{problem}");
    }
    assert!(problems.is_empty(), "{} are different", problems.len());
}
