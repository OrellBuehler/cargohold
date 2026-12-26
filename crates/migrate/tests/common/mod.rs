use std::sync::atomic::{AtomicUsize, Ordering};

use cargohold_contracts::{Result, db::Prompt};

#[derive(Debug, Default)]
pub struct InTurn(AtomicUsize);

impl Prompt for InTurn {
    fn confirm(&self, _question: &str) -> Result<bool> {
        Ok(true)
    }

    fn choose(&self, _question: &str, answers: &[String]) -> Result<usize> {
        Ok(self.0.fetch_add(1, Ordering::Relaxed) % answers.len())
    }
}

#[allow(dead_code)]
pub fn without_changes_of_renamed(
    sql: &[String],
    is_theirs: impl Fn(&str) -> bool,
) -> Vec<&String> {
    let renamed = sql.iter().filter_map(|sql| {
        let (table, columns) = sql.split_once(" RENAME COLUMN ")?;
        let name = columns.split_once(" TO ")?.1.trim_end_matches(';');
        Some([
            format!("{table} ALTER COLUMN {name} "),
            format!("{table} drop column {name};"),
            format!("{table} ADD COLUMN {name} "),
            format!("{table} ADD PRIMARY KEY ({name});"),
        ])
    });
    let renamed: Vec<_> = renamed.flatten().collect();
    let is_of_dropped = |line: &str| {
        let table = line.strip_suffix(" DISABLE ROW LEVEL SECURITY;");
        let drop = table.map(|table| table.replacen("ALTER", "DROP", 1) + " CASCADE;");
        !renamed.is_empty() && drop.is_some_and(|drop| sql.contains(&drop))
    };
    let is_beside_identity = |line: &str| {
        let table = line.split_once(" ALTER COLUMN ").map(|(table, _)| table);
        line.ends_with(" NOT NULL;")
            && table.is_some_and(|table| {
                let mut lines = sql.iter();
                lines.any(|line| line.starts_with(table) && line.contains(" IDENTITY"))
            })
    };
    let is_ours_only = |line: &str| {
        is_of_dropped(line)
            || is_beside_identity(line)
            || renamed.iter().any(|start| line.starts_with(start))
    };
    let kept = sql.iter();
    kept.filter(|sql| is_theirs(sql) || !is_ours_only(sql))
        .collect()
}
