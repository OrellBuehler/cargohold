use std::collections::HashSet;

use cargohold_contracts::{
    Database, Error, Result, SanitizedConfig, Toggle,
    db::{DbContext, Execute, ExecuteScript},
};
use cargohold_sql::{Schema, Table as Wanted, snake_case};
use tracing::info;

use crate::{
    database,
    snapshot::{Index, Snapshot, Table, key, or_public, schema_name},
    statement::{Name, literal, quote},
};

const MAX_NAME: usize = 60;
const METADATA: [&str; 9] = [
    "_objectKey",
    "_stored",
    "filename",
    "filesize",
    "height",
    "mimeType",
    "prefix",
    "url",
    "width",
];
const PREFIXES: [(&str, &str); 2] = [
    ("variants_", "sizes_"),
    ("version_variants_", "version_sizes_"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    ToSizes,
    ToVariants,
}

struct Rename {
    from: String,
    to: String,
}

pub struct IndexRename {
    pub columns: Vec<String>,
    from: Option<String>,
    legacy: String,
    pub to: String,
    pub unique: bool,
}

pub enum Step {
    Column { from: String, to: String },
    Index { from: String, to: IndexRename },
}

pub struct TableRenames {
    pub table: String,
    columns: Vec<Rename>,
    indexes: Vec<IndexRename>,
}

fn legacy_index_name(name: &str, number: usize) -> String {
    let suffix = match number {
        0 => "_idx".to_string(),
        number => format!("_{number}_idx"),
    };
    if name.chars().count() + suffix.len() <= MAX_NAME {
        return format!("{name}{suffix}");
    }
    let name: String = name.chars().take(MAX_NAME - suffix.len()).collect();
    format!("{name}{suffix}")
}

fn is_legacy_name(index: &str, legacy: &str) -> bool {
    let Some(name) = index.strip_suffix("_idx") else {
        return false;
    };
    let number = name.rsplit_once('_').and_then(|(_, number)| {
        let is_number = !number.is_empty() && number.bytes().all(|it| it.is_ascii_digit());
        is_number.then(|| number.parse().ok()).flatten()
    });
    index == legacy_index_name(legacy, number.unwrap_or(0))
}

fn variant_path(column: &str) -> Option<&str> {
    let suffixes = METADATA.iter().map(|name| format!("_{}", snake_case(name)));
    suffixes
        .filter_map(|suffix| column.strip_suffix(&suffix))
        .next()
}

fn legacy_base(index: &str, table: &str, current: &[String], legacy: &[String]) -> String {
    if let ([column], [legacy_column]) = (current, legacy)
        && let (Some(path), Some(legacy_path)) = (variant_path(column), variant_path(legacy_column))
        && is_legacy_name(index, &format!("{table}_{path}_{column}"))
    {
        return format!("{table}_{legacy_path}_{legacy_column}");
    }
    legacy.join("_")
}

fn renames(table: &Wanted, keys: &HashSet<String>, direction: Direction) -> Option<TableRenames> {
    let renamed = table.columns.iter().filter(|(key, _)| keys.contains(*key));
    let renamed = renamed.filter_map(|(_, column)| {
        let current = &column.name;
        let mut prefixes = PREFIXES.iter();
        let (legacy, rest) =
            prefixes.find_map(|(prefix, legacy)| Some((legacy, current.strip_prefix(prefix)?)))?;
        Some((current.clone(), format!("{legacy}{rest}")))
    });
    let renamed: Vec<_> = renamed.collect();
    if renamed.is_empty() {
        return None;
    }
    let legacy = |column: &String| {
        let mut renamed = renamed.iter();
        let found = renamed.find(|(current, _)| current == column);
        found.map(|(_, legacy)| legacy.clone())
    };
    let indexes = table.indexes.values().filter_map(|index| {
        let current = index.on.iter().map(|key| match table.columns.get(key) {
            Some(column) => column.name.clone(),
            None => key.clone(),
        });
        let current: Vec<_> = current.collect();
        if !current.iter().any(|column| legacy(column).is_some()) {
            return None;
        }
        let before = current.iter();
        let before = before.map(|column| legacy(column).unwrap_or_else(|| column.clone()));
        let before: Vec<_> = before.collect();
        let base = legacy_base(&index.name, &table.name, &current, &before);
        Some(match direction {
            Direction::ToVariants => IndexRename {
                columns: current,
                from: None,
                legacy: base,
                to: index.name.clone(),
                unique: index.unique,
            },
            Direction::ToSizes => IndexRename {
                columns: before,
                from: Some(index.name.clone()),
                to: legacy_index_name(&base, 0),
                legacy: base,
                unique: index.unique,
            },
        })
    });
    let indexes = indexes.collect();
    let columns = renamed.iter().map(|(current, legacy)| match direction {
        Direction::ToVariants => Rename {
            from: legacy.clone(),
            to: current.clone(),
        },
        Direction::ToSizes => Rename {
            from: current.clone(),
            to: legacy.clone(),
        },
    });
    Some(TableRenames {
        table: table.name.clone(),
        columns: columns.collect(),
        indexes,
    })
}

pub fn plan(config: &SanitizedConfig, schema: &Schema, direction: Direction) -> Vec<TableRenames> {
    let mut plan = Vec::new();
    for collection in &config.collections {
        let Toggle::Enabled(upload) = &collection.upload else {
            continue;
        };
        let keys = upload.variants.iter().flat_map(|variant| {
            METADATA.iter().flat_map(|name| {
                let key = format!("variants_{}_{name}", variant.name);
                [format!("version_{key}"), key]
            })
        });
        let keys: HashSet<_> = keys.collect();
        let slug = snake_case(&collection.slug);
        let versions = format!("_{slug}{}", schema.options.versions_suffix);
        let versions = collection.versions.is_enabled().then_some(versions);
        for name in [Some(slug), versions].into_iter().flatten() {
            let name = schema.table_name(&name);
            if let Some(table) = name.and_then(|name| schema.table(name)) {
                plan.extend(renames(table, &keys, direction));
            }
        }
    }
    plan
}

fn field(column: &str) -> Option<(&'static str, &'static str)> {
    let fields = [
        ("version_sizes", "version.sizes"),
        ("version_variants", "version.variants"),
        ("sizes", "sizes"),
        ("variants", "variants"),
    ];
    fields.into_iter().find(|(name, _)| belongs(column, name))
}

fn belongs(column: &str, field: &str) -> bool {
    let rest = column.strip_prefix(field);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
}

fn check(renames: &TableRenames, table: &Table, place: &str, before: &str) -> Result<()> {
    let has = |name: &str| table.columns.contains_key(name);
    let refuse = |from: &str, to: &str, fields: &str| {
        Err(Error::internal(format!(
            "Cannot {before} because {place} \"{}\" contains both {fields}\"{from}\" and \
             \"{to}\"{}. Move or rename the existing destination data first.",
            table.name,
            if fields.is_empty() { "" } else { " fields" },
        )))
    };
    for Rename { from, to } in &renames.columns {
        if has(from) && has(to) {
            return refuse(from, to, "");
        }
    }
    let first = renames.columns.first();
    let fields = first.and_then(|first| Some((field(&first.from)?, field(&first.to)?)));
    if let Some(((from, from_path), (to, to_path))) = fields {
        let mut columns = table.columns.keys();
        let has_source = columns.clone().any(|column| belongs(column, from));
        let has_other = columns.any(|column| {
            belongs(column, to) && !renames.columns.iter().any(|it| it.to == *column)
        });
        if has_source && has_other {
            return refuse(from_path, to_path, "the ");
        }
    }
    Ok(())
}

pub fn renamed(before: &Snapshot, plan: &[TableRenames]) -> Result<Snapshot> {
    let mut snapshot = before.clone();
    for renames in plan {
        let mut tables = snapshot.tables.values_mut();
        let Some(table) = tables.find(|table| table.name == renames.table) else {
            continue;
        };
        check(renames, table, "snapshot table", CREATE)?;
        for Rename { from, to } in &renames.columns {
            if let Some(mut column) = table.columns.shift_remove(from) {
                column.name.clone_from(to);
                table.columns.insert(to.clone(), column);
            }
        }
        for name in table.indexes.keys().cloned().collect::<Vec<_>>() {
            let index = &mut table.indexes[&name];
            for column in &mut index.columns {
                let mut renamed = renames.columns.iter();
                if let Some(rename) = renamed.find(|it| it.from == column.expression) {
                    column.expression.clone_from(&rename.to);
                }
            }
            let mut targets = renames.indexes.iter();
            let Some(target) = targets.find(|target| has_columns(&table.indexes[&name], target))
            else {
                continue;
            };
            if name != target.to && table.indexes.contains_key(&target.to) {
                return Err(Error::internal(format!(
                    "Cannot {CREATE} because snapshot table \"{}\" contains both indexes \
                     \"{name}\" and \"{}\". Move or rename the existing destination index first.",
                    table.name, target.to
                )));
            }
            if let Some(mut index) = table.indexes.shift_remove(&name) {
                index.name.clone_from(&target.to);
                table.indexes.insert(target.to.clone(), index);
            }
        }
    }
    Ok(snapshot)
}

fn has_columns(index: &Index, wanted: &IndexRename) -> bool {
    let columns = index.columns.iter().map(|column| &column.expression);
    columns.eq(wanted.columns.iter())
}

fn is_compatible(index: &Index, wanted: &IndexRename) -> bool {
    has_columns(index, wanted) && index.is_unique == wanted.unique && index.filter.is_none()
}

fn incompatible(name: &str, table: &str) -> Error {
    Error::internal(format!(
        "Cannot run the sizes-to-variants migration because index \"{name}\" on table \"{table}\" \
         does not match the expected columns, uniqueness, or predicate."
    ))
}

fn index_to_rename<'a>(table: &'a Table, wanted: &IndexRename) -> Result<Option<&'a str>> {
    if let Some(index) = table.indexes.get(&wanted.to) {
        return match is_compatible(index, wanted) {
            true => Ok(None),
            false => Err(incompatible(&index.name, &table.name)),
        };
    }
    let source = match &wanted.from {
        Some(from) => table.indexes.get(from),
        None => {
            let known = table.indexes.values();
            let known = known.filter(|index| is_legacy_name(&index.name, &wanted.legacy));
            let known: Vec<_> = known.collect();
            let mut compatible = known.iter().filter(|index| is_compatible(index, wanted));
            compatible.next().or(known.first()).copied()
        }
    };
    match source {
        Some(index) if !is_compatible(index, wanted) => Err(incompatible(&index.name, &table.name)),
        source => Ok(source.map(|index| index.name.as_str())),
    }
}

fn free_name(table: &Table, wanted: &IndexRename, taken: &mut HashSet<String>) -> String {
    let mut existing = table.indexes.values();
    let done = existing
        .find(|index| is_compatible(index, wanted) && is_legacy_name(&index.name, &wanted.legacy));
    let name = match done {
        Some(index) => index.name.clone(),
        None => {
            let mut names = (0..).map(|number| legacy_index_name(&wanted.legacy, number));
            names
                .find(|name| !taken.contains(name))
                .unwrap_or_else(|| wanted.to.clone())
        }
    };
    taken.insert(name.clone());
    name
}

pub const RUN: &str = "run the sizes-to-variants migration";
pub const CREATE: &str = "create the sizes-to-variants migration";

pub fn check_tables<'a>(
    plan: &[TableRenames],
    doing: &str,
    find: impl Fn(&str) -> Option<&'a Table>,
) -> Result<()> {
    for renames in plan {
        if let Some(table) = find(&renames.table) {
            check(renames, table, "table", doing)?;
        }
    }
    Ok(())
}

pub fn steps(
    table: &mut Table,
    renames: TableRenames,
    direction: Direction,
    taken: &mut HashSet<String>,
) -> Result<Vec<Step>> {
    let mut steps = Vec::new();
    for Rename { from, to } in renames.columns {
        if !table.columns.contains_key(&from) {
            continue;
        }
        let columns = table.indexes.values_mut();
        let columns = columns.flat_map(|index| &mut index.columns);
        for column in columns.filter(|column| column.expression == from) {
            column.expression.clone_from(&to);
        }
        steps.push(Step::Column { from, to });
    }
    info!(
        "sizes-to-variants: renamed {} column(s) on \"{}\"",
        steps.len(),
        table.name
    );
    for mut wanted in renames.indexes {
        if direction == Direction::ToSizes {
            wanted.to = free_name(table, &wanted, taken);
        }
        if let Some(from) = index_to_rename(table, &wanted)? {
            steps.push(Step::Index {
                from: from.into(),
                to: wanted,
            });
        }
    }
    Ok(steps)
}

pub async fn migrate(
    db: &dyn Database,
    ctx: &DbContext,
    config: &SanitizedConfig,
    schema: &Schema,
    direction: Direction,
) -> Result<()> {
    let plan = plan(config, schema, direction);
    let place = schema_name(schema);
    let mut database = database::read(db, ctx, or_public(place)).await?;
    check_tables(&plan, RUN, |name| database.tables.get(&key(place, name)))?;
    let mut taken = HashSet::new();
    if direction == Direction::ToSizes {
        let query = format!(
            "select relname as name from pg_class where relnamespace = {}::regnamespace",
            literal(&quote(or_public(place)))
        );
        let names = db.execute(ctx, Execute::new(query)).await?;
        let names = names.iter().filter_map(|row| row["name"].as_str());
        taken.extend(names.map(String::from));
    }
    let mut script = Vec::new();
    for renames in plan {
        let Some(table) = database.tables.get_mut(&key(place, &renames.table)) else {
            continue;
        };
        let name = Name::of(table);
        for step in steps(table, renames, direction, &mut taken)? {
            script.push(match step {
                Step::Column { from, to } => {
                    let (from, to) = (quote(&from), quote(&to));
                    format!("alter table {name} rename column {from} to {to};")
                }
                Step::Index { from, to } => {
                    let from = Name::new(&table.schema, &from);
                    format!("alter index {from} rename to {};", quote(&to.to))
                }
            });
        }
    }
    if script.is_empty() {
        return Ok(());
    }
    db.execute_script(ctx, ExecuteScript::new(script.join("\n")))
        .await
}
