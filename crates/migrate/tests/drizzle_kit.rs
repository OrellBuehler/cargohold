use std::{
    env, fs,
    sync::atomic::{AtomicUsize, Ordering},
};

use cargohold_contracts::{Result, Value, db::Prompt};
use cargohold_migrate::{
    diff::{Mode, changes},
    snapshot::Snapshot,
    statement::sql,
};

#[derive(Debug, Default)]
struct InTurn(AtomicUsize);

impl Prompt for InTurn {
    fn confirm(&self, _question: &str) -> Result<bool> {
        Ok(true)
    }

    fn choose(&self, _question: &str, answers: &[String]) -> Result<usize> {
        Ok(self.0.fetch_add(1, Ordering::Relaxed) % answers.len())
    }
}

#[test]
fn writes_the_same_sql_as_drizzle_kit() {
    let file = env::var("DRIZZLE_KIT_CASES")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/drizzle-kit.jsonl").into());
    let cases = fs::read_to_string(file).unwrap();
    let mut different = Vec::new();
    let mut total = 0;
    for line in cases.lines() {
        total += 1;
        let case: Value = serde_json::from_str(line).unwrap();
        let snapshot = |name: &str| Snapshot::from_json(&case[name].to_string()).unwrap();
        let (before, after) = (snapshot("before"), snapshot("after"));
        let prompt = InTurn::default();
        let ours = changes(&before, &after, Mode::Migration, Some(&prompt)).unwrap();
        let ours = sql(&ours);
        let theirs: Vec<_> = case["sql"]
            .as_array()
            .unwrap()
            .iter()
            .map(|sql| sql.as_str().unwrap())
            .collect();
        if ours != theirs {
            different.push((case["seed"].clone(), ours.join("\n"), theirs.join("\n")));
        }
    }
    different.sort_by_key(|(_, ours, theirs)| ours.len() + theirs.len());
    for (seed, ours, theirs) in different.iter().take(5) {
        println!("--- {seed}, ours\n{ours}\n--- {seed}, drizzle-kit\n{theirs}\n");
    }
    assert!(
        different.is_empty(),
        "{} of {total} are different",
        different.len()
    );
}
