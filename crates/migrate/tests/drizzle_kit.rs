mod common;

use std::{env, fs};

use cargohold_contracts::Value;
use cargohold_migrate::{Mode, Snapshot, changes, sql};
use common::{InTurn, without_changes_of_renamed};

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
        if without_changes_of_renamed(&ours, |sql| theirs.contains(&sql)) != theirs {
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
