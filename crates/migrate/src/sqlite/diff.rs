use std::collections::HashSet;

use cargohold_contracts::{Result, db::Prompt};
use indexmap::IndexMap;

use super::{
    change::{Change, Rebuild, default_text},
    snapshot::{Column, Index, Snapshot, Table},
    text::{normal, tokens},
};
use crate::{
    diff::{difference_by, resolve},
    snapshot::ForeignKey,
};

pub fn changes(
    before: &Snapshot,
    after: &Snapshot,
    prompt: Option<&dyn Prompt>,
) -> Result<Vec<Change>> {
    let mut before = before.clone();
    let mut changes: Vec<_> = before
        .views
        .values()
        .filter(|view| !view.is_existing)
        .map(|view| Change::DropView(view.name.clone()))
        .collect();

    let tables = difference_by(&before.tables, &after.tables, |_, _| true);
    let tables = resolve(
        tables.added,
        tables.deleted,
        prompt,
        "table",
        |name| format!("Is {name} table created or renamed from another table?"),
        |table| table.name.clone(),
    )?;
    for (from, to) in &tables.renamed {
        rename_table(&mut before, &from.name, &to.name);
        changes.push(Change::RenameTable {
            from: from.name.clone(),
            to: to.name.clone(),
        });
    }

    let mut renamed = Vec::new();
    for (name, table) in &before.tables {
        let Some(after) = after.tables.get(name) else {
            continue;
        };
        let columns = difference_by(&table.columns, &after.columns, |_, _| true);
        let columns = resolve(
            columns.added,
            columns.deleted,
            prompt,
            "column",
            |column| {
                format!(
                    "Is {column} column in {name} table created or renamed from another column?"
                )
            },
            |column| column.name.clone(),
        )?;
        let columns = columns.renamed.into_iter();
        renamed.extend(columns.map(|(from, to)| (name.clone(), from.name, to.name)));
    }
    for (table, from, to) in renamed {
        rename_column(&mut before, &table, &from, &to);
        changes.push(Change::RenameColumn { table, from, to });
    }

    let mut dropped_indexes = Vec::new();
    let mut changed_tables = Vec::new();
    let mut added_indexes = Vec::new();
    let create = |table: &Table, index: &Index| Change::CreateIndex {
        table: table.clone(),
        index: index.clone(),
    };
    for (name, table) in &before.tables {
        let Some(after) = after.tables.get(name) else {
            continue;
        };
        let is_rebuilt = needs_rebuild(table, after);
        if is_rebuilt {
            changed_tables.push(rebuild(table, after));
        } else {
            changed_tables.extend(alter(table, after));
        }
        let indexes = difference_by(&table.indexes, &after.indexes, is_same_index);
        if is_rebuilt {
            added_indexes.extend(after.indexes.values().map(|index| create(after, index)));
        } else {
            let dropped = indexes.dropped();
            dropped_indexes.extend(dropped.map(|index| Change::DropIndex(index.name.clone())));
            added_indexes.extend(indexes.created().map(|index| create(after, index)));
        }
    }

    changes.extend(dropped_indexes);
    let deleted = tables.deleted.into_iter();
    changes.extend(deleted.map(|table| Change::DropTable(table.name)));
    changes.extend(tables.created.iter().cloned().map(Change::CreateTable));
    changes.extend(changed_tables);
    for table in &tables.created {
        changes.extend(table.indexes.values().map(|index| create(table, index)));
    }
    changes.extend(added_indexes);
    Ok(changes)
}

fn rename_key<T>(entries: &mut IndexMap<String, T>, from: &str, to: &str) {
    if let Some(index) = entries.get_index_of(from) {
        let _ = entries.replace_index(index, to.into());
    }
}

fn foreign_keys(snapshot: &mut Snapshot) -> impl Iterator<Item = &mut ForeignKey> {
    let tables = snapshot.tables.values_mut();
    tables.flat_map(|table| table.foreign_keys.values_mut())
}

fn rename_table(snapshot: &mut Snapshot, from: &str, to: &str) {
    rename_key(&mut snapshot.tables, from, to);
    if let Some(table) = snapshot.tables.get_mut(to) {
        table.name = to.into();
    }
    for key in foreign_keys(snapshot) {
        for table in [&mut key.table_from, &mut key.table_to] {
            if table == from {
                *table = to.into();
            }
        }
    }
}

pub fn rename_column(snapshot: &mut Snapshot, table: &str, from: &str, to: &str) {
    let rename = |columns: &mut Vec<String>| {
        for column in columns.iter_mut().filter(|column| *column == from) {
            *column = to.into();
        }
    };
    if let Some(table) = snapshot.tables.get_mut(table) {
        rename_key(&mut table.columns, from, to);
        if let Some(column) = table.columns.get_mut(to) {
            column.name = to.into();
        }
        table
            .indexes
            .values_mut()
            .for_each(|index| rename(&mut index.columns));
        let keys = table.composite_primary_keys.values_mut();
        keys.for_each(|key| rename(&mut key.columns));
    }
    for key in foreign_keys(snapshot) {
        if key.table_from == table {
            rename(&mut key.columns_from);
        }
        if key.table_to == table {
            rename(&mut key.columns_to);
        }
    }
}

fn is_same_column(before: &Column, after: &Column) -> bool {
    let default = |column: &Column| {
        let default = column.default.as_ref();
        default.map(|default| normal(&default_text(default)))
    };
    let generated = |column: &Column| {
        let generated = column.generated.as_ref();
        generated.map(|it| (normal(&it.expression), it.kind.to_lowercase()))
    };
    before.kind.eq_ignore_ascii_case(&after.kind)
        && before.primary_key == after.primary_key
        && before.not_null == after.not_null
        && before.autoincrement == after.autoincrement
        && default(before) == default(after)
        && generated(before) == generated(after)
}

fn is_same_index(before: &Index, after: &Index) -> bool {
    let columns = |index: &Index| -> Vec<_> {
        let columns = index.columns.iter();
        columns.map(|column| normal(column)).collect()
    };
    let filter = |index: &Index| index.filter.as_ref().map(|filter| normal(filter));
    before.is_unique == after.is_unique
        && columns(before) == columns(after)
        && filter(before).unwrap_or_default() == filter(after).unwrap_or_default()
}

fn rule(key: &ForeignKey) -> String {
    let action = |action: &Option<String>| match action.as_deref() {
        None | Some("") => "no action".into(),
        Some(action) => action.to_lowercase(),
    };
    let actions = (action(&key.on_update), action(&key.on_delete));
    format!(
        "{:?}",
        (&key.columns_from, &key.table_to, &key.columns_to, actions)
    )
}

fn is_constant(default: &str) -> bool {
    let is_current = |word: &&str| {
        let word = word.to_ascii_uppercase();
        ["CURRENT_TIME", "CURRENT_DATE", "CURRENT_TIMESTAMP"].contains(&word.as_str())
    };
    let tokens = tokens(default);
    !tokens
        .iter()
        .any(|token| token.starts_with('(') || is_current(token))
}

fn reference_of<'a>(table: &'a Table, column: &str) -> Option<&'a ForeignKey> {
    let mut keys = table.foreign_keys.values();
    keys.find(|key| key.columns_from == [column])
}

fn can_be_added(table: &Table, column: &Column) -> bool {
    let default = column.default.as_ref().map(default_text);
    let is_empty = default.is_none();
    let mut keys = table.composite_primary_keys.values();
    !column.primary_key
        && column.generated.is_none()
        && !(column.not_null && is_empty)
        && default.is_none_or(|default| is_constant(&default))
        && (is_empty || reference_of(table, &column.name).is_none())
        && !keys.any(|key| key.columns.contains(&column.name))
}

fn needs_rebuild(before: &Table, after: &Table) -> bool {
    let columns = difference_by(&before.columns, &after.columns, is_same_column);
    if !columns.changed.is_empty()
        || columns.deleted.iter().any(|column| column.primary_key)
        || columns
            .added
            .iter()
            .any(|column| !can_be_added(after, column))
    {
        return true;
    }
    let names = |table: &Table| -> HashSet<Vec<String>> {
        let keys = table.composite_primary_keys.values();
        keys.map(|key| key.columns.clone()).collect()
    };
    let checks = |table: &Table| -> HashSet<String> {
        let checks = table.check_constraints.values();
        checks.map(|check| normal(&check.value)).collect()
    };
    let uniques = |table: &Table| -> HashSet<Vec<String>> {
        let uniques = table.unique_constraints.values();
        uniques.map(|unique| unique.columns.clone()).collect()
    };
    if names(before) != names(after)
        || checks(before) != checks(after)
        || uniques(before) != uniques(after)
    {
        return true;
    }
    let rules = |table: &Table, is_kept: &dyn Fn(&ForeignKey) -> bool| -> Vec<String> {
        let keys = table.foreign_keys.values().filter(|key| is_kept(key));
        let mut rules: Vec<_> = keys.map(rule).collect();
        rules.sort();
        rules.dedup();
        rules
    };
    let is_new = |key: &ForeignKey| {
        let [column] = key.columns_from.as_slice() else {
            return false;
        };
        columns.added.iter().any(|added| added.name == *column)
            && reference_of(after, column) == Some(key)
    };
    rules(before, &|_| true) != rules(after, &|key| !is_new(key))
}

fn rebuild(before: &Table, after: &Table) -> Change {
    let is_copied = |name: &&String| {
        let old = before.columns.get(*name);
        old.is_some() && after.columns[*name].generated.is_none()
    };
    let kept = after.columns.keys().filter(is_copied).cloned();
    let dropped = before.columns.keys();
    let dropped = dropped.filter(|name| !after.columns.contains_key(*name));
    let required = after.columns.values().filter(|column| {
        column.not_null
            && column.default.is_none()
            && column.generated.is_none()
            && !before.columns.contains_key(&column.name)
    });
    Change::Rebuild(Box::new(Rebuild {
        table: after.clone(),
        kept: kept.collect(),
        dropped: dropped.cloned().collect(),
        required: required.map(|column| column.name.clone()).collect(),
    }))
}

fn alter(before: &Table, after: &Table) -> Vec<Change> {
    let columns = difference_by(&before.columns, &after.columns, |_, _| true);
    let dropped = columns.deleted.iter().map(|column| Change::DropColumn {
        table: after.name.clone(),
        column: column.name.clone(),
    });
    let added = columns.added.iter().map(|column| Change::AddColumn {
        table: after.name.clone(),
        column: (*column).clone(),
        reference: reference_of(after, &column.name).cloned(),
    });
    dropped.chain(added).collect()
}
