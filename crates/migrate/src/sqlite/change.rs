use cargohold_contracts::Value;
use cargohold_sql::value_text;

use super::snapshot::{Column, Index, Table};
use crate::snapshot::ForeignKey;

const TURN_OFF: &str = "PRAGMA foreign_keys=OFF;";
const TURN_ON: &str = "PRAGMA foreign_keys=ON;";

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    DropView(String),
    RenameTable {
        from: String,
        to: String,
    },
    RenameColumn {
        table: String,
        from: String,
        to: String,
    },
    DropIndex(String),
    DropTable(String),
    CreateTable(Table),
    Rebuild(Box<Rebuild>),
    DropColumn {
        table: String,
        column: String,
    },
    AddColumn {
        table: String,
        column: Column,
        reference: Option<ForeignKey>,
    },
    CreateIndex {
        table: Table,
        index: Index,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rebuild {
    pub table: Table,
    pub kept: Vec<String>,
    pub dropped: Vec<String>,
    pub required: Vec<String>,
}

pub fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn quoted(names: &[String], separator: &str) -> String {
    let names: Vec<_> = names.iter().map(|name| quote(name)).collect();
    names.join(separator)
}

pub fn default_text(value: &Value) -> String {
    value_text(value).unwrap_or_else(|| "null".into())
}

pub fn column_sql(column: &Column) -> String {
    let mut sql = format!("{} {}", quote(&column.name), column.kind);
    if column.primary_key {
        sql += " PRIMARY KEY";
    }
    if column.autoincrement {
        sql += " AUTOINCREMENT";
    }
    if let Some(default) = &column.default {
        sql += &format!(" DEFAULT {}", default_text(default));
    }
    if let Some(generated) = &column.generated {
        let kind = generated.kind.to_uppercase();
        sql += &format!(" GENERATED ALWAYS AS {} {kind}", generated.expression);
    }
    if column.not_null {
        sql += " NOT NULL";
    }
    sql
}

fn references(key: &ForeignKey) -> String {
    let action = |event: &str, action: &Option<String>| match action {
        Some(action) if !action.is_empty() => format!(" ON {event} {action}"),
        _ => String::new(),
    };
    format!(
        "REFERENCES {}({}){}{}",
        quote(&key.table_to),
        quoted(&key.columns_to, ","),
        action("UPDATE", &key.on_update),
        action("DELETE", &key.on_delete),
    )
}

fn create_table(table: &Table, name: &str) -> String {
    let mut items: Vec<_> = table.columns.values().map(column_sql).collect();
    for key in table.composite_primary_keys.values() {
        items.push(format!("PRIMARY KEY({})", quoted(&key.columns, ", ")));
    }
    for key in table.foreign_keys.values() {
        let columns = quoted(&key.columns_from, ",");
        items.push(format!("FOREIGN KEY ({columns}) {}", references(key)));
    }
    for unique in table.unique_constraints.values() {
        let (name, columns) = (quote(&unique.name), quoted(&unique.columns, ","));
        items.push(format!("CONSTRAINT {name} UNIQUE({columns})"));
    }
    for check in table.check_constraints.values() {
        items.push(format!(
            "CONSTRAINT {} CHECK({})",
            quote(&check.name),
            check.value
        ));
    }
    let items = items.join(",\n\t");
    format!("CREATE TABLE {} (\n\t{items}\n);", quote(name))
}

fn rebuild(rebuild: &Rebuild) -> Vec<String> {
    let table = &rebuild.table;
    let name = format!("__new_{}", table.name);
    let (new, old) = (quote(&name), quote(&table.name));
    let mut sql = vec![create_table(table, &name)];
    if !rebuild.kept.is_empty() {
        let columns = quoted(&rebuild.kept, ", ");
        sql.push(format!(
            "INSERT INTO {new} ({columns}) SELECT {columns} FROM {old};"
        ));
    }
    sql.push(format!("DROP TABLE {old};"));
    sql.push(format!("ALTER TABLE {new} RENAME TO {old};"));
    sql
}

impl Change {
    pub fn sql(&self) -> Vec<String> {
        vec![match self {
            Self::DropView(name) => format!("DROP VIEW {};", quote(name)),
            Self::RenameTable { from, to } => {
                format!("ALTER TABLE {} RENAME TO {};", quote(from), quote(to))
            }
            Self::RenameColumn { table, from, to } => format!(
                "ALTER TABLE {} RENAME COLUMN {} TO {};",
                quote(table),
                quote(from),
                quote(to)
            ),
            Self::DropIndex(name) => format!("DROP INDEX {};", quote(name)),
            Self::DropTable(name) => format!("DROP TABLE {};", quote(name)),
            Self::CreateTable(table) => create_table(table, &table.name),
            Self::Rebuild(change) => return rebuild(change),
            Self::DropColumn { table, column } => {
                format!(
                    "ALTER TABLE {} DROP COLUMN {};",
                    quote(table),
                    quote(column)
                )
            }
            Self::AddColumn {
                table,
                column,
                reference,
            } => {
                let reference = reference
                    .as_ref()
                    .map(|key| format!(" {}", references(key)));
                format!(
                    "ALTER TABLE {} ADD {}{};",
                    quote(table),
                    column_sql(column),
                    reference.unwrap_or_default(),
                )
            }
            Self::CreateIndex { table, index } => {
                let unique = if index.is_unique { "UNIQUE " } else { "" };
                let columns =
                    index
                        .columns
                        .iter()
                        .map(|column| match table.columns.contains_key(column) {
                            true => quote(column),
                            false => column.clone(),
                        });
                let columns: Vec<_> = columns.collect();
                let filter = index.filter.as_ref();
                let filter = filter.map(|filter| format!(" WHERE {filter}"));
                format!(
                    "CREATE {unique}INDEX {} ON {} ({}){};",
                    quote(&index.name),
                    quote(&table.name),
                    columns.join(","),
                    filter.unwrap_or_default(),
                )
            }
        }]
    }

    fn drops_a_table(&self) -> bool {
        matches!(self, Self::DropTable(_) | Self::Rebuild(_))
    }
}

pub fn sql(changes: &[Change]) -> Vec<String> {
    let mut sql: Vec<_> = changes.iter().flat_map(Change::sql).collect();
    if changes.iter().any(Change::drops_a_table) {
        sql.insert(0, TURN_OFF.into());
        sql.push(TURN_ON.into());
    }
    sql
}
