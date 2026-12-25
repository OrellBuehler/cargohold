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
    texts.map(|text| short(text.as_str().unwrap())).collect()
}

fn short(sql: &str) -> String {
    let parts = sql.split('"').enumerate();
    let parts = parts.map(|(position, part)| match position % 2 {
        1 => part.get(..63).unwrap_or(part),
        _ => part,
    });
    parts.collect::<Vec<_>>().join("\"")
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
        let after = Snapshot::from_json(&case["after"].to_string()).unwrap();
        let own = after.schemas.keys().next();
        let reset = match own {
            Some(own) => format!("drop schema if exists \"{own}\" cascade;"),
            None => "drop schema if exists public cascade; create schema public;".into(),
        };
        run(db, &reset).await.unwrap();
        run(db, case["setup"].as_str().unwrap()).await.unwrap();
        let schema = own.map_or("public", String::as_str);
        let plan = async || {
            let before = read(db, &ctx, schema).await?;
            let prompt = InTurn::default();
            Plan::new(db, &ctx, before, after.clone(), Some(&prompt)).await
        };
        let ours = plan().await.unwrap();
        let theirs = texts(&case["statements"]);
        let mut warnings = texts(&case["warnings"]);
        let is_needless = |sql: &str| {
            let dropped = sql.strip_suffix(" DISABLE ROW LEVEL SECURITY;");
            let dropped = dropped.map(|sql| sql.replace("ALTER", "DROP") + " CASCADE;");
            let is_dropped = dropped.is_some_and(|sql| ours.statements.contains(&sql));
            let is_long = sql.split('"').any(|name| name.len() == 63);
            let is_mixed_case = own.is_some()
                && sql.starts_with("DROP SEQUENCE ")
                && sql[14..].contains(char::is_uppercase);
            sql.contains(" SET DEFAULT ") || is_dropped || is_long || is_mixed_case
        };
        let theirs = theirs.iter();
        let mut theirs: Vec<_> = theirs
            .filter(|sql| ours.statements.contains(*sql) || !is_needless(sql))
            .collect();
        let is_added = |warning: &&String| {
            ["the view", "the policy", "row level"]
                .iter()
                .any(|part| warning.contains(part))
        };
        let shared = ours.warnings.iter().filter(|warning| !is_added(warning));
        let mut shared: Vec<_> = shared.collect();
        shared.sort();
        warnings.sort();
        let mut statements =
            without_changes_of_renamed(&ours.statements, |sql| theirs.iter().any(|it| *it == sql));
        statements.sort();
        theirs.sort();
        let renames_long = |sql: &&String| {
            sql.contains(" RENAME COLUMN ") && sql.split('"').any(|name| name.len() == 63)
        };
        let takes_long = |sql: &String| {
            let columns = sql
                .split_once(" RENAME COLUMN ")
                .map(|(_, columns)| columns);
            columns.is_some_and(|columns| {
                columns.split('"').filter(|name| name.len() == 63).count() == 1
            })
        };
        let takes_long = texts(&case["statements"]).iter().any(takes_long);
        let is_same = statements == theirs && shared.into_iter().eq(&warnings);
        if !is_same && !takes_long && !theirs.iter().any(renames_long) {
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
