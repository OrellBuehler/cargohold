use std::{env, fs};

use cargohold_contracts::Value;
use cargohold_migrate::{Snapshot, row_id_plan};
use cargohold_sql::IdColumn;

#[test]
fn plans_row_ids_like_payload_with_drizzle_kit() {
    let Ok(file) = env::var("DRIZZLE_KIT_CASES") else {
        return;
    };
    let cases = fs::read_to_string(file).unwrap();
    let mut different = 0;
    let mut kinds = [0; 3];
    for line in cases.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let snapshot = |name: &str| Snapshot::from_json(&case[name].to_string()).unwrap();
        let id = match case["idType"].as_str().unwrap() {
            "uuid" => IdColumn::Uuid,
            "uuidv7" => IdColumn::UuidV7,
            _ => IdColumn::Serial,
        };
        let seed = &case["seed"];
        let is_same = match row_id_plan(&snapshot("before"), &snapshot("after"), id) {
            Err(error) => {
                kinds[0] += 1;
                let error = error.to_string();
                let is_same = case["error"] == *error.trim_start_matches("APIError: ");
                if !is_same {
                    println!("--- {seed}, ours\n{error}\n--- theirs\n{}", case["error"]);
                }
                is_same
            }
            Ok((ours, plan)) => {
                kinds[1 + usize::from(plan.is_some())] += 1;
                let plan = plan.map(|plan| serde_json::to_value(plan).unwrap());
                let theirs = case.get("plan").cloned();
                if plan != theirs {
                    println!("--- {seed}, plans differ\n{plan:?}\n--- theirs\n{theirs:?}");
                }
                let same_tables = case.get("snapshot").is_some() && ours == snapshot("snapshot");
                if !same_tables {
                    println!("--- {seed}, snapshots differ {}", case["error"]);
                }
                plan == theirs && same_tables
            }
        };
        different += usize::from(!is_same);
    }
    let [errors, without, with] = kinds;
    println!("{errors} errors, {without} without rows, {with} plans");
    assert_eq!(different, 0);
}
