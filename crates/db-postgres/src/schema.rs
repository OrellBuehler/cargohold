use std::fmt::Write;

use cargohold_contracts::{Result, Value};
use cargohold_sql::{Column, ColumnDefault, ColumnKind, OnDelete, Schema, Table};
use tokio_postgres::Client;

use crate::pool::database_error;

pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn default_expression(default: &ColumnDefault, kind: &ColumnKind) -> String {
    let text = match default {
        ColumnDefault::Now => return "now()".into(),
        ColumnDefault::RandomUuid => return "gen_random_uuid()".into(),
        ColumnDefault::Value(Value::Null) => return "null".into(),
        ColumnDefault::Value(value @ (Value::Bool(_) | Value::Number(_)))
            if !matches!(kind, ColumnKind::Json) =>
        {
            return value.to_string();
        }
        ColumnDefault::Value(Value::String(text)) if !matches!(kind, ColumnKind::Json) => {
            literal(text)
        }
        ColumnDefault::Value(Value::Array(point)) if matches!(kind, ColumnKind::Geometry) => {
            let point: Vec<_> = point.iter().map(ToString::to_string).collect();
            return literal(&format!("SRID=4326;POINT({})", point.join(" ")));
        }
        ColumnDefault::Value(value) => literal(&value.to_string()),
    };
    match kind {
        ColumnKind::Enum { .. } | ColumnKind::Json => format!("{text}::{}", kind.type_name()),
        _ => text,
    }
}

fn column_definition(column: &Column) -> String {
    let kind = match &column.kind {
        ColumnKind::Serial => "serial".into(),
        kind => kind.type_name(),
    };
    let mut definition = format!("{} {kind}", quote(&column.name));
    if column.primary_key {
        definition += " primary key";
    }
    if let Some(default) = &column.default {
        definition += " default ";
        definition += &default_expression(default, &column.kind);
    }
    if column.not_null {
        definition += " not null";
    }
    definition
}

fn create_table(table: &Table) -> String {
    let columns: Vec<_> = table.columns.values().map(column_definition).collect();
    format!(
        "create table {} ({});\n",
        quote(&table.name),
        columns.join(", ")
    )
}

fn create_type(name: &str, options: &[String]) -> String {
    let options: Vec<_> = options.iter().map(|option| literal(option)).collect();
    format!("create type {name} as enum ({});\n", options.join(", "))
}

fn named<'a>(table: &'a Table, key: &'a str) -> &'a str {
    table.columns.get(key).map_or(key, |column| &column.name)
}

fn add_constraints(sql: &mut String, table: &Table) {
    let inline = table.columns.values().filter_map(|column| {
        let reference = column.reference.as_ref()?;
        let name = format!("{}_{}_{}_id_fk", table.name, column.name, reference.table);
        Some((name, column.name.as_str(), reference))
    });
    let keys = table.foreign_keys.values().map(|key| {
        let column = named(table, &key.column);
        (key.name.clone(), column, &key.reference)
    });
    for (name, column, reference) in inline.chain(keys) {
        let action = match reference.on_delete {
            OnDelete::Cascade => "cascade",
            OnDelete::SetNull => "set null",
        };
        let _ = writeln!(
            sql,
            "alter table {} add constraint {} foreign key ({}) references {} (\"id\") on delete {action};",
            quote(&table.name),
            quote(&name),
            quote(column),
            quote(&reference.table),
        );
    }
}

fn add_indexes(sql: &mut String, table: &Table) {
    for index in table.indexes.values() {
        let unique = if index.unique { "unique " } else { "" };
        let columns: Vec<_> = index
            .on
            .iter()
            .map(|key| quote(named(table, key)))
            .collect();
        let _ = writeln!(
            sql,
            "create {unique}index {} on {} using btree ({});",
            quote(&index.name),
            quote(&table.name),
            columns.join(", "),
        );
    }
}

fn missing(schema: &Schema, known_tables: &[String], known_types: &[String]) -> String {
    let tables: Vec<_> = schema
        .tables
        .values()
        .filter(|table| !known_tables.contains(&table.name))
        .collect();
    let mut sql = String::new();
    let mut types: Vec<String> = known_types.iter().map(|name| quote(name)).collect();
    for column in tables.iter().flat_map(|table| table.columns.values()) {
        let options = match &column.kind {
            ColumnKind::Enum { options, .. } => options,
            ColumnKind::Locale => &schema.locales,
            ColumnKind::Geometry if !types.contains(&"postgis".into()) => {
                sql += "create extension if not exists postgis;\n";
                types.push("postgis".into());
                continue;
            }
            _ => continue,
        };
        let name = column.kind.type_name();
        if !types.contains(&name) {
            sql += &create_type(&name, options);
            types.push(name);
        }
    }
    sql.extend(tables.iter().map(|table| create_table(table)));
    for table in &tables {
        add_constraints(&mut sql, table);
    }
    for table in tables {
        add_indexes(&mut sql, table);
    }
    sql
}

async fn names(client: &Client, query: &str) -> Result<Vec<String>> {
    let rows = client.query(query, &[]).await.map_err(database_error)?;
    let names = rows.iter().map(|row| row.try_get(0));
    Ok(names.collect::<Result<_, _>>()?)
}

pub(crate) async fn create_missing(
    client: &Client,
    schema: &Schema,
    drop_database: bool,
) -> Result<()> {
    if drop_database {
        client
            .batch_execute("drop schema if exists public cascade; create schema public")
            .await
            .map_err(database_error)?;
    }
    let tables = names(
        client,
        "select tablename::text from pg_tables where schemaname = current_schema()",
    );
    let types = names(
        client,
        "select typname::text from pg_type where typtype = 'e' and typnamespace = current_schema()::regnamespace",
    );
    let sql = missing(schema, &tables.await?, &types.await?);
    if !sql.is_empty() {
        client.batch_execute(&sql).await.map_err(database_error)?;
    }
    Ok(())
}
