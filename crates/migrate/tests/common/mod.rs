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
            format!("{table} ADD PRIMARY KEY ({name});"),
        ])
    });
    let renamed: Vec<_> = renamed.flatten().collect();
    let kept = sql.iter();
    kept.filter(|sql| is_theirs(sql) || !renamed.iter().any(|start| sql.starts_with(start)))
        .collect()
}
