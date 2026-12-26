use cargohold_contracts::{Document, Result, Value, json};
use cargohold_sql::{
    Column, ColumnDefault, ColumnKind, Dialect, ForeignKey, IdColumn, Index, Options, Schema, Table,
};

use crate::config::{config, options};
use cargohold_migrate::{Snapshot, sqlite};

pub fn compare(dump: &Value) -> Result<Vec<String>> {
    let options = options(&dump["adapter"])?;
    let config = config(&dump["config"])?;
    let schema = Schema::new(&config, options.clone())?;
    let ours: Vec<(String, Value)> = schema
        .tables
        .values()
        .map(|table| (table.name.clone(), describe(table, &options)))
        .collect();
    let mut differences = Vec::new();
    let theirs = dump["tables"].as_object().cloned().unwrap_or_default();
    let our_names: Vec<&str> = ours.iter().map(|(name, _)| name.as_str()).collect();
    let their_names: Vec<&str> = theirs.keys().map(String::as_str).collect();
    if our_names != their_names {
        differences.push(format!(
            "tables\n      Payload   {their_names:?}\n      Cargohold {our_names:?}"
        ));
    }
    let is_sqlite = options.dialect == Dialect::Sqlite;
    for (name, table) in ours.iter().filter(|_| !is_sqlite) {
        if let Some(theirs) = theirs.get(name) {
            difference(name, &normalize(theirs), table, &mut differences);
        }
    }
    let mut ours = match is_sqlite {
        true => json!(sqlite::Snapshot::of(&schema, &Default::default())?),
        false => json!(Snapshot::of(&schema, &Default::default())?),
    };
    ours["id"] = dump["snapshot"]["id"].clone();
    if dump["isChangedByHooks"] == false {
        difference("snapshot", &dump["snapshot"], &ours, &mut differences);
    }
    Ok(differences)
}

fn difference(path: &str, theirs: &Value, ours: &Value, differences: &mut Vec<String>) {
    match (theirs, ours) {
        (Value::Object(theirs), Value::Object(ours)) => {
            let keys = |object: &Document| object.keys().cloned().collect::<Vec<_>>();
            if keys(theirs) != keys(ours) {
                differences.push(format!(
                    "{path}\n      Payload   {:?}\n      Cargohold {:?}",
                    keys(theirs),
                    keys(ours)
                ));
            }
            for (key, theirs) in theirs {
                if let Some(ours) = ours.get(key) {
                    difference(&format!("{path}.{key}"), theirs, ours, differences);
                }
            }
        }
        (theirs, ours) if theirs != ours => differences.push(format!(
            "{path}\n      Payload   {theirs}\n      Cargohold {ours}"
        )),
        _ => {}
    }
}

fn by_name(items: &Value) -> impl Iterator<Item = &Value> {
    items.as_object().into_iter().flat_map(Document::values)
}

fn normalize(table: &Value) -> Value {
    let columns: Document = table["columns"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, column)| {
            let mut column = column.clone();
            if let Some(column) = column.as_object_mut() {
                for unused in ["mode", "precision", "withTimezone"] {
                    column.shift_remove(unused);
                }
                column.sort_keys();
            }
            (key.clone(), column)
        })
        .collect();
    let indexes: Document = by_name(&table["indexes"])
        .map(|index| {
            let on = match &index["on"] {
                Value::String(column) => json!([column]),
                on => on.clone(),
            };
            let unique = index["unique"].as_bool().unwrap_or_default();
            let name = index["name"].as_str().unwrap_or_default();
            (name.into(), json!({ "on": on, "unique": unique }))
        })
        .collect();
    let foreign_keys: Document = by_name(&table["foreignKeys"])
        .map(|key| {
            let name = key["name"].as_str().unwrap_or_default();
            let key = json!({
                "column": key["columns"][0],
                "onDelete": key["onDelete"],
                "table": key["foreignColumns"][0]["table"],
            });
            (name.into(), key)
        })
        .collect();
    json!({ "columns": columns, "foreignKeys": foreign_keys, "indexes": indexes })
}

fn describe(table: &Table, options: &Options) -> Value {
    let columns: Document = table
        .columns
        .iter()
        .map(|(key, column)| (key.clone(), describe_column(column, options)))
        .collect();
    let indexes: Document = table
        .indexes
        .values()
        .map(
            |Index {
                 name, on, unique, ..
             }| (name.clone(), json!({ "on": on, "unique": unique })),
        )
        .collect();
    let foreign_keys: Document = table
        .foreign_keys
        .values()
        .map(|key| {
            let ForeignKey {
                name,
                column,
                reference,
            } = key;
            let key = json!({
                "column": column,
                "onDelete": reference.on_delete.sql(),
                "table": reference.table,
            });
            (name.clone(), key)
        })
        .collect();
    json!({ "columns": columns, "foreignKeys": foreign_keys, "indexes": indexes })
}

fn describe_column(column: &Column, options: &Options) -> Value {
    let mut described = Document::new();
    let mut set = |key: &str, value: Value| {
        described.insert(key.into(), value);
    };
    set("name", column.name.as_str().into());
    let type_name = match &column.kind {
        ColumnKind::Boolean => "boolean",
        ColumnKind::Enum { name, options } => {
            set("enumName", name.as_str().into());
            set("options", json!(options));
            "enum"
        }
        ColumnKind::Custom(name) => name,
        ColumnKind::Geometry => "geometry",
        ColumnKind::Integer => "integer",
        ColumnKind::Json => "jsonb",
        ColumnKind::Locale => {
            set("locale", true.into());
            "enum"
        }
        ColumnKind::Numeric => "numeric",
        ColumnKind::Serial => "serial",
        ColumnKind::Text => "text",
        ColumnKind::Timestamp => "timestamp",
        ColumnKind::Uuid => "uuid",
        ColumnKind::Varchar => "varchar",
    };
    set("type", type_name.into());
    if column.not_null {
        set("notNull", true.into());
    }
    if column.primary_key {
        set("primaryKey", true.into());
        if column.kind == ColumnKind::Uuid && options.id == IdColumn::UuidV7 {
            set("defaultV7", true.into());
        }
    }
    match &column.default {
        Some(ColumnDefault::Now) => set("defaultNow", true.into()),
        Some(ColumnDefault::RandomUuid) => set("defaultRandom", true.into()),
        Some(ColumnDefault::Sql(sql)) => set("default", sql.as_str().into()),
        Some(ColumnDefault::Value(value)) => set("default", value.clone()),
        None => {}
    }
    if let Some(reference) = &column.reference {
        set(
            "reference",
            json!({
                "name": reference.column,
                "onDelete": reference.on_delete.sql(),
                "table": reference.table,
            }),
        );
    }
    described.sort_keys();
    described.into()
}
