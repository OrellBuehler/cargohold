use cargohold_contracts::{Error, Result, db::Prompt};
use indexmap::IndexMap;

use crate::{
    snapshot::{Column, Enum, Index, IndexColumn, Snapshot, Table, key},
    statement::{ColumnChange, Name, Statement, without_array},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Migration,
    Push,
}

struct Difference<'a, T> {
    deleted: Vec<&'a T>,
    added: Vec<&'a T>,
    changed: Vec<(&'a T, &'a T)>,
}

fn difference<'a, T: PartialEq>(
    before: &'a IndexMap<String, T>,
    after: &'a IndexMap<String, T>,
) -> Difference<'a, T> {
    difference_by(before, after, |before, after| before == after)
}

fn difference_by<'a, T>(
    before: &'a IndexMap<String, T>,
    after: &'a IndexMap<String, T>,
    is_same: impl Fn(&T, &T) -> bool,
) -> Difference<'a, T> {
    let missing = |from: &'a IndexMap<String, T>, in_: &IndexMap<String, T>| {
        let missing = from.iter().filter(|(key, _)| !in_.contains_key(*key));
        missing.map(|(_, value)| value).collect()
    };
    let changed = before.iter().filter_map(|(key, before)| {
        let after = after.get(key)?;
        (!is_same(before, after)).then_some((before, after))
    });
    Difference {
        deleted: missing(before, after),
        added: missing(after, before),
        changed: changed.collect(),
    }
}

impl<'a, T> Difference<'a, T> {
    fn is_empty(&self) -> bool {
        self.deleted.is_empty() && self.added.is_empty() && self.changed.is_empty()
    }

    fn dropped(&self) -> impl Iterator<Item = &'a T> {
        let changed = self.changed.iter().map(|(before, _)| *before);
        self.deleted.iter().copied().chain(changed)
    }

    fn created(&self) -> impl Iterator<Item = &'a T> {
        let changed = self.changed.iter().map(|(_, after)| *after);
        self.added.iter().copied().chain(changed)
    }
}

struct Resolved<T> {
    created: Vec<T>,
    deleted: Vec<T>,
    renamed: Vec<(T, T)>,
}

fn resolve<T: Clone>(
    added: Vec<&T>,
    deleted: Vec<&T>,
    prompt: Option<&dyn Prompt>,
    entity: &str,
    question: impl Fn(&str) -> String,
    name: impl Fn(&T) -> String,
) -> Result<Resolved<T>> {
    let mut left: Vec<T> = deleted.into_iter().cloned().collect();
    let mut resolved = Resolved {
        created: Vec::new(),
        deleted: Vec::new(),
        renamed: Vec::new(),
    };
    for item in added {
        if left.is_empty() {
            resolved.created.push(item.clone());
            continue;
        }
        let new = name(item);
        let question = question(&new);
        let Some(prompt) = prompt else {
            return Err(Error::internal(format!(
                "{question}\nAnswer this question in a terminal. Without one nothing is changed."
            )));
        };
        let renames = left.iter().map(|old| {
            let old = name(old);
            format!("~ {old} › {new} rename {entity}")
        });
        let answers: Vec<_> = std::iter::once(format!("+ {new} create {entity}"))
            .chain(renames)
            .collect();
        match prompt.choose(&question, &answers)? {
            answer if answer > 0 && answer <= left.len() => {
                resolved
                    .renamed
                    .push((left.remove(answer - 1), item.clone()));
            }
            _ => resolved.created.push(item.clone()),
        }
    }
    resolved.deleted = left;
    Ok(resolved)
}

fn display(schema: &str, name: &str) -> String {
    match schema {
        "" | "public" => name.into(),
        schema => format!("{schema}.{name}"),
    }
}

fn is_same_index(mode: Mode, before: &Index, after: &Index) -> bool {
    let is_same_column = |before: &IndexColumn, after: &IndexColumn| {
        let expression = |column: &IndexColumn| match (mode, column.is_expression) {
            (Mode::Push, true) => String::new(),
            _ => column.expression.clone(),
        };
        expression(before) == expression(after)
            && before.asc == after.asc
            && before.nulls == after.nulls
            && (mode == Mode::Push
                || before.is_expression == after.is_expression
                    && before.opclass.as_deref().unwrap_or_default()
                        == after.opclass.as_deref().unwrap_or_default())
    };
    before.name == after.name
        && before.is_unique == after.is_unique
        && before.method == after.method
        && before.with == after.with
        && before.columns.len() == after.columns.len()
        && before
            .columns
            .iter()
            .zip(&after.columns)
            .all(|(before, after)| is_same_column(before, after))
        && (mode == Mode::Push
            || before.concurrently == after.concurrently && before.filter == after.filter)
}

struct TableChange<'a> {
    name: Name,
    before: &'a Table,
    after: &'a Table,
}

fn is_same_type(before: &str, after: &str) -> bool {
    before.replacen(" (", "(", 1) == after.replacen(" (", "(", 1)
}

fn column_changes(
    mode: Mode,
    before: &Snapshot,
    after: &Snapshot,
    old: &Column,
    new: &Column,
) -> Vec<ColumnChange> {
    if old.kind != new.kind && is_same_type(&old.kind, &new.kind) {
        return Vec::new();
    }
    let is_enum = |snapshot: &Snapshot, column: &Column| {
        let schema = column.type_schema.as_deref().unwrap_or("undefined");
        let key = key(schema, without_array(&column.kind));
        snapshot.enums.contains_key(&key)
    };
    let mut changes = Vec::new();
    if old.kind != new.kind {
        changes.push(ColumnChange::SetType {
            from: old.kind.clone(),
            was_enum: is_enum(before, old),
            is_enum: is_enum(after, new),
        });
    }
    if old.default != new.default {
        changes.push(match new.default {
            Some(_) => ColumnChange::SetDefault,
            None => ColumnChange::DropDefault,
        });
    }
    if old.not_null != new.not_null {
        changes.push(match new.not_null {
            true => ColumnChange::SetNotNull,
            false => ColumnChange::DropNotNull,
        });
    }
    match (&old.identity, &new.identity) {
        (None, Some(new)) => changes.push(ColumnChange::SetIdentity(new.clone())),
        (Some(old), Some(new)) if old != new => {
            changes.push(ColumnChange::ChangeIdentity(old.clone(), new.clone()));
        }
        (Some(_), None) => changes.push(ColumnChange::DropIdentity),
        _ => {}
    }
    match (&old.generated, &new.generated) {
        (Some(_), None) => changes.push(ColumnChange::DropGenerated),
        (Some(_), Some(_)) if mode == Mode::Push => {}
        (old, Some(_)) if old != &new.generated => changes.push(ColumnChange::SetGenerated),
        _ => {}
    }
    changes
}

fn added_values(before: &Enum, after: &Enum) -> Option<Vec<(String, Option<String>)>> {
    let mut known = before.values.iter().peekable();
    let mut added = Vec::new();
    for value in &after.values {
        if known.peek() == Some(&value) {
            known.next();
        } else if before.values.contains(value) {
            return None;
        } else {
            added.push((value.clone(), known.peek().map(|next| (*next).clone())));
        }
    }
    known.next().is_none().then_some(added)
}

pub fn changes(
    before: &Snapshot,
    after: &Snapshot,
    mode: Mode,
    prompt: Option<&dyn Prompt>,
) -> Result<Vec<Statement>> {
    let mut before = before.clone();

    let schemas = difference_by(&before.schemas, &after.schemas, |_, _| true);
    let schemas = resolve(
        schemas.added,
        schemas.deleted,
        prompt,
        "schema",
        |name| format!("Is {name} schema created or renamed from another schema?"),
        String::clone,
    )?;
    for (from, to) in &schemas.renamed {
        let renamed = |schema: &mut String| {
            if schema == from {
                schema.clone_from(to);
            }
        };
        before.tables.values_mut().for_each(|table| {
            renamed(&mut table.schema);
        });
        before.enums.values_mut().for_each(|value| {
            renamed(&mut value.schema);
        });
        before.sequences.values_mut().for_each(|sequence| {
            renamed(&mut sequence.schema);
        });
    }
    let by_name = |schema: &str, name: &str| key(schema, name);
    before.tables = before
        .tables
        .into_values()
        .map(|table| (by_name(&table.schema, &table.name), table))
        .collect();
    before.enums = before
        .enums
        .into_values()
        .map(|value| (by_name(&value.schema, &value.name), value))
        .collect();
    before.sequences = before
        .sequences
        .into_values()
        .map(|sequence| (by_name(&sequence.schema, &sequence.name), sequence))
        .collect();

    let enums = difference(&before.enums, &after.enums);
    let enums = resolve(
        enums.added,
        enums.deleted,
        prompt,
        "enum",
        |name| format!("Is {name} enum created or renamed from another enum?"),
        |value| display(&value.schema, &value.name),
    )?;
    for (from, to) in &enums.renamed {
        if let Some(index) = before.enums.get_index_of(&key(&from.schema, &from.name)) {
            let values = Enum {
                name: to.name.clone(),
                schema: to.schema.clone(),
                values: from.values.clone(),
            };
            let _ = before.enums.replace_index(index, key(&to.schema, &to.name));
            before.enums[index] = values;
        }
        let columns = before
            .tables
            .values_mut()
            .flat_map(|table| table.columns.values_mut());
        for column in columns {
            let schema = column.type_schema.as_deref().unwrap_or("public");
            if schema == from.schema && column.kind == from.name {
                column.kind.clone_from(&to.name);
                column.type_schema = Some(to.schema.clone());
            }
        }
    }

    let tables = difference(&before.tables, &after.tables);
    let tables = resolve(
        tables.added,
        tables.deleted,
        prompt,
        "table",
        |name| format!("Is {name} table created or renamed from another table?"),
        |table| display(&table.schema, &table.name),
    )?;
    for (from, to) in &tables.renamed {
        if let Some(index) = before.tables.get_index_of(&key(&from.schema, &from.name)) {
            let _ = before
                .tables
                .replace_index(index, key(&to.schema, &to.name));
            before.tables[index].name.clone_from(&to.name);
            before.tables[index].schema.clone_from(&to.schema);
        }
    }

    let mut renamed_columns = Vec::new();
    let mut dropped_columns = Vec::new();
    let mut added_columns = Vec::new();
    for (key, table) in &mut before.tables {
        let Some(after) = after.tables.get(key).filter(|after| *after != table) else {
            continue;
        };
        let name = Name::of(table);
        let columns = difference(&table.columns, &after.columns);
        let columns = resolve(
            columns.added,
            columns.deleted,
            prompt,
            "column",
            |column| {
                let table = &name.name;
                format!(
                    "Is {column} column in {table} table created or renamed from another column?"
                )
            },
            |column| column.name.clone(),
        )?;
        for (from, to) in columns.renamed {
            if let Some(index) = table.columns.get_index_of(&from.name) {
                let _ = table.columns.replace_index(index, to.name.clone());
                table.columns[index].name.clone_from(&to.name);
            }
            renamed_columns.push(Statement::RenameColumn {
                table: name.clone(),
                from: from.name,
                to: to.name,
            });
        }
        let dropped = columns.deleted.into_iter();
        dropped_columns
            .extend(dropped.map(|column| Statement::DropColumn(name.clone(), column.name)));
        let added = columns.created.into_iter();
        added_columns.extend(added.map(|column| Statement::AddColumn(name.clone(), column)));
    }
    let changed: Vec<_> = before
        .tables
        .iter()
        .filter_map(|(key, before)| {
            let after = after.tables.get(key)?;
            (before != after).then(|| TableChange {
                name: Name::of(before),
                before,
                after,
            })
        })
        .collect();

    let mut dropped_uniques = Vec::new();
    let mut added_uniques = Vec::new();
    let mut dropped_checks = Vec::new();
    let mut added_checks = Vec::new();
    let mut dropped_keys = Vec::new();
    let mut added_keys = Vec::new();
    let mut replaced_keys = Vec::new();
    let mut dropped_foreign_keys = Vec::new();
    let mut added_foreign_keys = Vec::new();
    let mut dropped_indexes = Vec::new();
    let mut added_indexes = Vec::new();
    let mut replaced_indexes = (Vec::new(), Vec::new());
    let mut dropped_policies = Vec::new();
    let mut added_policies = Vec::new();
    let mut changed_columns = Vec::new();
    let mut is_any_changed = false;
    for TableChange {
        name,
        before: old,
        after: new,
    } in &changed
    {
        let columns = difference(&old.columns, &new.columns);
        let indexes = difference_by(&old.indexes, &new.indexes, |before, after| {
            is_same_index(mode, before, after)
        });
        let foreign_keys = difference_by(&old.foreign_keys, &new.foreign_keys, |before, after| {
            let plain = |key: &crate::snapshot::ForeignKey| {
                let mut key = key.clone();
                key.schema_to.get_or_insert_with(|| "public".into());
                key.on_delete.get_or_insert_default();
                key.on_update.get_or_insert_default();
                key
            };
            plain(before) == plain(after)
        });
        let keys = difference(&old.composite_primary_keys, &new.composite_primary_keys);
        let uniques = difference(&old.unique_constraints, &new.unique_constraints);
        let policies = difference(&old.policies, &new.policies);
        let checks = difference(&old.check_constraints, &new.check_constraints);
        is_any_changed |= !columns.changed.is_empty()
            || !indexes.is_empty()
            || !foreign_keys.is_empty()
            || !keys.is_empty()
            || !uniques.is_empty()
            || !policies.is_empty()
            || !checks.is_empty()
            || old.is_rls_enabled != new.is_rls_enabled;

        let mut dropped_primary = Vec::new();
        let mut added_primary = Vec::new();
        let mut others = Vec::new();
        for (old, new) in &columns.changed {
            if old.kind != new.kind && is_same_type(&old.kind, &new.kind) {
                continue;
            }
            let change =
                |change| Statement::AlterColumn(name.clone(), (*new).clone(), Box::new(change));
            match (old.primary_key, new.primary_key) {
                (true, false) => dropped_primary.push(change(ColumnChange::DropPrimaryKey)),
                (false, true) => added_primary.push(change(ColumnChange::SetPrimaryKey)),
                _ => {}
            }
            others.extend(
                column_changes(mode, &before, after, old, new)
                    .into_iter()
                    .map(change),
            );
        }
        changed_columns.extend(
            dropped_primary
                .into_iter()
                .chain(added_primary)
                .chain(others),
        );

        let table = || name.clone();
        let is_other_key = keys.added.first().map(|key| (&key.name, &key.columns))
            != keys.deleted.first().map(|key| (&key.name, &key.columns));
        if is_other_key {
            added_keys.extend(
                keys.added
                    .iter()
                    .map(|key| Statement::AddPrimaryKey(table(), (*key).clone())),
            );
            dropped_keys.extend(
                keys.deleted
                    .iter()
                    .map(|key| Statement::DropPrimaryKey(table(), (*key).clone())),
            );
        }
        for (old, new) in &keys.changed {
            replaced_keys.push(Statement::DropPrimaryKey(table(), (*old).clone()));
            replaced_keys.push(Statement::AddPrimaryKey(table(), (*new).clone()));
        }
        dropped_uniques.extend(
            uniques
                .dropped()
                .map(|it| Statement::DropUnique(table(), it.clone())),
        );
        added_uniques.extend(
            uniques
                .created()
                .map(|it| Statement::AddUnique(table(), it.clone())),
        );
        let checks = match mode {
            Mode::Push => Difference {
                changed: Vec::new(),
                ..checks
            },
            Mode::Migration => checks,
        };
        dropped_checks.extend(
            checks
                .dropped()
                .map(|it| Statement::DropCheck(table(), it.clone())),
        );
        added_checks.extend(
            checks
                .created()
                .map(|it| Statement::AddCheck(table(), it.clone())),
        );
        dropped_foreign_keys.extend(
            foreign_keys
                .dropped()
                .map(|it| Statement::DropForeignKey(table(), it.clone())),
        );
        added_foreign_keys.extend(
            foreign_keys
                .created()
                .map(|it| Statement::AddForeignKey(table(), it.clone())),
        );
        dropped_policies.extend(
            policies
                .dropped()
                .map(|it| Statement::DropPolicy(table(), it.clone())),
        );
        added_policies.extend(
            policies
                .created()
                .map(|it| Statement::CreatePolicy(table(), it.clone())),
        );
        dropped_indexes.extend(
            indexes
                .deleted
                .iter()
                .map(|it| Statement::DropIndex(table(), (*it).clone())),
        );
        added_indexes.extend(
            indexes
                .added
                .iter()
                .map(|it| Statement::CreateIndex(table(), (*it).clone())),
        );
        for (old, new) in &indexes.changed {
            replaced_indexes
                .0
                .push(Statement::DropIndex(table(), (*old).clone()));
            replaced_indexes
                .1
                .push(Statement::CreateIndex(table(), (*new).clone()));
        }
    }
    dropped_indexes.append(&mut replaced_indexes.0);
    added_indexes.append(&mut replaced_indexes.1);

    let mut enabled_rls = Vec::new();
    let mut disabled_rls = Vec::new();
    if is_any_changed {
        for (key, table) in &after.tables {
            let old = before.tables.get(key);
            let had_policies = old.is_some_and(|old| !old.policies.is_empty());
            let was_enabled = old.is_some_and(|old| old.is_rls_enabled);
            let has_policies = !table.policies.is_empty();
            let name = Name::of(table);
            if table.is_rls_enabled != was_enabled && table.is_rls_enabled
                || !had_policies && has_policies && !table.is_rls_enabled
            {
                enabled_rls.push(Statement::EnableRls(name));
            } else if !table.is_rls_enabled && !has_policies && (had_policies || was_enabled) {
                disabled_rls.push(Statement::DisableRls(name));
            }
        }
        for (key, table) in &before.tables {
            let is_dropped = !after.tables.contains_key(key);
            if is_dropped && !table.is_rls_enabled && mode == Mode::Migration {
                disabled_rls.push(Statement::DisableRls(Name::of(table)));
            }
        }
    }
    for table in &tables.created {
        let name = Name::of(table);
        let policies = table.policies.values();
        added_policies
            .extend(policies.map(|policy| Statement::CreatePolicy(name.clone(), policy.clone())));
    }

    let mut added_enum_values = Vec::new();
    let mut replaced_enums = Vec::new();
    for (old, new) in difference(&before.enums, &after.enums).changed {
        let name = Name::new(&new.schema, &new.name);
        match added_values(old, new) {
            Some(values) => added_enum_values.extend(values.into_iter().map(|(value, before)| {
                Statement::AddEnumValue {
                    name: name.clone(),
                    value,
                    before,
                }
            })),
            None => replaced_enums.push(Statement::ReplaceEnum {
                values: new.clone(),
                columns: columns_with(after, new),
            }),
        }
    }

    let sequences = difference(&before.sequences, &after.sequences);
    let views = difference(&before.views, &after.views);

    let mut statements = Vec::new();
    statements.extend(schemas.created.into_iter().map(Statement::CreateSchema));
    statements.extend(
        schemas
            .renamed
            .into_iter()
            .map(|(from, to)| Statement::RenameSchema { from, to }),
    );
    statements.extend(enums.created.into_iter().map(Statement::CreateEnum));
    for (from, to) in &enums.renamed {
        if from.schema != to.schema {
            statements.push(Statement::MoveEnum {
                from: Name::new(&from.schema, &from.name),
                schema: to.schema.clone(),
            });
        }
    }
    for (from, to) in &enums.renamed {
        if from.name != to.name {
            statements.push(Statement::RenameEnum {
                from: Name::new(&to.schema, &from.name),
                name: to.name.clone(),
            });
        }
    }
    statements.extend(added_enum_values);
    statements.extend(
        sequences
            .added
            .iter()
            .map(|it| Statement::CreateSequence((*it).clone())),
    );
    statements.extend(
        sequences
            .changed
            .iter()
            .map(|(_, it)| Statement::AlterSequence((*it).clone())),
    );
    statements.extend(tables.created.iter().cloned().map(Statement::CreateTable));
    statements.extend(enabled_rls);
    statements.extend(disabled_rls);
    let is_managed = |view: &&crate::snapshot::View| !view.is_existing;
    statements.extend(
        views
            .dropped()
            .filter(is_managed)
            .map(|view| Statement::DropView(view.clone())),
    );
    statements.extend(tables.deleted.iter().cloned().map(Statement::DropTable));
    for (from, to) in &tables.renamed {
        if from.schema != to.schema {
            let public = |schema: &str| match schema {
                "" => "public".to_string(),
                schema => schema.into(),
            };
            statements.push(Statement::MoveTable {
                from: Name::new(&public(&from.schema), &from.name),
                schema: public(&to.schema),
            });
        }
    }
    for (from, to) in &tables.renamed {
        if from.name != to.name {
            statements.push(Statement::RenameTable {
                from: Name::new(&to.schema, &from.name),
                name: to.name.clone(),
            });
        }
    }
    statements.extend(renamed_columns);
    statements.extend(dropped_uniques);
    statements.extend(dropped_checks);
    statements.extend(dropped_foreign_keys);
    statements.extend(replaced_enums);
    statements.extend(dropped_indexes);
    statements.extend(dropped_keys);
    statements.extend(changed_columns);
    statements.extend(added_keys);
    statements.extend(added_columns);
    for table in &tables.created {
        let keys = table.foreign_keys.values();
        statements.extend(keys.map(|key| Statement::AddForeignKey(Name::of(table), key.clone())));
    }
    for table in &tables.created {
        let indexes = table.indexes.values();
        statements
            .extend(indexes.map(|index| Statement::CreateIndex(Name::of(table), index.clone())));
    }
    statements.extend(added_foreign_keys);
    statements.extend(added_indexes);
    statements.extend(dropped_columns);
    statements.extend(replaced_keys);
    statements.extend(added_uniques);
    statements.extend(added_checks);
    statements.extend(
        views
            .created()
            .filter(is_managed)
            .map(|view| Statement::CreateView(view.clone())),
    );
    statements.extend(dropped_policies);
    statements.extend(added_policies);
    statements.extend(
        enums
            .deleted
            .iter()
            .map(|value| Statement::DropEnum(Name::new(&value.schema, &value.name))),
    );
    statements.extend(
        sequences
            .deleted
            .iter()
            .map(|sequence| Statement::DropSequence(Name::new(&sequence.schema, &sequence.name))),
    );
    statements.extend(schemas.deleted.into_iter().map(Statement::DropSchema));
    Ok(without_repeated(statements))
}

fn columns_with(snapshot: &Snapshot, values: &Enum) -> Vec<(Name, Column)> {
    let columns = snapshot.tables.values().flat_map(|table| {
        table
            .columns
            .values()
            .map(|column| (Name::of(table), column.clone()))
    });
    let columns = columns.filter(|(_, column)| {
        without_array(&column.kind) == values.name
            && column.type_schema.as_deref() == Some(&values.schema)
    });
    columns.collect()
}

fn without_repeated(statements: Vec<Statement>) -> Vec<Statement> {
    let is_kept = |statement: &Statement| {
        let Statement::AlterColumn(table, column, change) = statement else {
            return true;
        };
        let any = |is_hidden: &dyn Fn(&Column, &ColumnChange) -> bool| {
            statements.iter().any(|other| match other {
                Statement::AlterColumn(other, column, change) => {
                    other == table && is_hidden(column, change)
                }
                _ => false,
            })
        };
        match change.as_ref() {
            ColumnChange::DropNotNull => {
                !any(&|_, change| matches!(change, ColumnChange::DropIdentity))
            }
            ColumnChange::SetNotNull => {
                !any(&|_, change| matches!(change, ColumnChange::SetIdentity(_)))
            }
            ColumnChange::SetDefault => {
                let is_set = any(&|other, change| {
                    matches!(change, ColumnChange::SetType { .. }) && other.name == column.name
                });
                let is_replaced = statements.iter().any(|other| match other {
                    Statement::ReplaceEnum { columns, .. } => columns
                        .iter()
                        .any(|(other, it)| other == table && it.name == column.name),
                    _ => false,
                });
                !is_set && !is_replaced
            }
            _ => true,
        }
    };
    let kept = statements.iter().filter(|statement| is_kept(statement));
    kept.cloned().collect()
}
