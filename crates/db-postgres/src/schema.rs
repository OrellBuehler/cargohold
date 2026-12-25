use std::fmt::Write;

use cargohold_contracts::Value;
use cargohold_sql::{Column, ColumnDefault, ColumnType, Schema, Table};

pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(crate) fn type_name(column_type: ColumnType) -> &'static str {
    match column_type {
        ColumnType::Boolean => "boolean",
        ColumnType::Integer | ColumnType::Serial => "integer",
        ColumnType::Json => "jsonb",
        ColumnType::Numeric => "numeric",
        ColumnType::Point => "geometry(Point)",
        ColumnType::Timestamp => "timestamp(3) with time zone",
        ColumnType::Varchar => "varchar",
    }
}

fn default_expression(default: &ColumnDefault) -> String {
    let text = match default {
        ColumnDefault::Now => return "now()".into(),
        ColumnDefault::Value(Value::Null) => return "null".into(),
        ColumnDefault::Value(value @ (Value::Bool(_) | Value::Number(_))) => {
            return value.to_string();
        }
        ColumnDefault::Value(Value::String(text)) => text.clone(),
        ColumnDefault::Value(value) => value.to_string(),
    };
    format!("'{}'", text.replace('\'', "''"))
}

fn column_definition(column: &Column, is_id: bool) -> String {
    let column_type = match column.column_type {
        ColumnType::Serial => "serial",
        column_type => type_name(column_type),
    };
    let mut definition = format!("{} {column_type}", quote(&column.name));
    if is_id {
        definition += " primary key";
    }
    if let Some(default) = &column.default {
        definition += " default ";
        definition += &default_expression(default);
    }
    if column.not_null {
        definition += " not null";
    }
    definition
}

fn create_table(table: &Table) -> String {
    let columns: Vec<_> = table
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| column_definition(column, index == 0))
        .collect();
    format!(
        "create table {} ({});\n",
        quote(&table.name),
        columns.join(", ")
    )
}

fn relation_tables(schema: &Schema) -> impl Iterator<Item = &Table> {
    schema
        .tables
        .values()
        .filter_map(|table| table.relations.as_ref())
        .map(|relations| &relations.table)
}

pub(crate) fn create_missing_tables(schema: &Schema, existing: &[String]) -> String {
    let missing: Vec<_> = schema
        .tables
        .values()
        .chain(relation_tables(schema))
        .filter(|table| !existing.contains(&table.name))
        .collect();
    let mut sql = String::new();
    let mut columns = missing.iter().flat_map(|table| &table.columns);
    if columns.any(|column| column.column_type == ColumnType::Point) {
        sql += "create extension if not exists postgis;\n";
    }
    sql.extend(missing.iter().map(|table| create_table(table)));
    for table in missing {
        for column in &table.columns {
            if let Some(reference) = &column.references {
                let action = if reference.cascades {
                    "cascade"
                } else {
                    "set null"
                };
                let _ = writeln!(
                    sql,
                    "alter table {} add constraint {} foreign key ({}) references {} (\"id\") on delete {action};",
                    quote(&table.name),
                    quote(&reference.name),
                    quote(&column.name),
                    quote(&reference.table),
                );
            }
        }
        for index in &table.indexes {
            let unique = if index.unique { "unique " } else { "" };
            let _ = writeln!(
                sql,
                "create {unique}index {} on {} using btree ({});",
                quote(&index.name),
                quote(&table.name),
                quote(&index.column),
            );
        }
    }
    sql
}
