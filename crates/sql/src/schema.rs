mod build;
mod fields;

use std::{collections::HashMap, sync::Arc};

use cargohold_contracts::{FlattenedBlock, Result, SanitizedConfig, Value};
use indexmap::IndexMap;

pub(crate) use fields::is_virtual;

use crate::name::snake_case;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Postgres,
    Sqlite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IdColumn {
    #[default]
    Serial,
    Uuid,
    UuidV7,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub dialect: Dialect,
    pub id: IdColumn,
    pub locales_suffix: String,
    pub relations_suffix: String,
    pub versions_suffix: String,
    pub blocks_as_json: bool,
    pub schema_name: Option<String>,
}

impl Options {
    pub fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            id: IdColumn::default(),
            locales_suffix: "_locales".into(),
            relations_suffix: "_rels".into(),
            versions_suffix: "_v".into(),
            blocks_as_json: false,
            schema_name: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Schema {
    pub options: Options,
    pub tables: IndexMap<String, Table>,
    pub locales: Vec<String>,
    constraints: HashMap<String, HashMap<String, String>>,
    names: HashMap<String, String>,
    block_numbers: HashMap<(String, usize), usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub name: String,
    pub columns: IndexMap<String, Column>,
    pub foreign_keys: IndexMap<String, ForeignKey>,
    pub indexes: IndexMap<String, Index>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnKind,
    pub not_null: bool,
    pub primary_key: bool,
    pub default: Option<ColumnDefault>,
    pub reference: Option<Reference>,
}

impl Column {
    pub fn new(name: impl Into<String>, kind: ColumnKind) -> Self {
        Self {
            name: name.into(),
            kind,
            not_null: false,
            primary_key: false,
            default: None,
            reference: None,
        }
    }

    pub fn required(name: impl Into<String>, kind: ColumnKind) -> Self {
        Self {
            not_null: true,
            ..Self::new(name, kind)
        }
    }

    pub fn primary(kind: ColumnKind) -> Self {
        Self {
            primary_key: true,
            ..Self::new("id", kind)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColumnDefault {
    Now,
    RandomUuid,
    Value(Value),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Boolean,
    Enum { name: String, options: Vec<String> },
    Geometry,
    Integer,
    Json,
    Locale,
    Numeric,
    Serial,
    Text,
    Timestamp,
    Uuid,
    Varchar,
}

impl ColumnKind {
    pub fn type_name(&self) -> String {
        match self {
            Self::Boolean => "boolean",
            Self::Enum { name, .. } => return format!("\"{}\"", name.replace('"', "\"\"")),
            Self::Geometry => "geometry(Point)",
            Self::Integer | Self::Serial => "integer",
            Self::Json => "jsonb",
            Self::Locale => "\"_locales\"",
            Self::Numeric => "numeric",
            Self::Text => "text",
            Self::Timestamp => "timestamp(3) with time zone",
            Self::Uuid => "uuid",
            Self::Varchar => "varchar",
        }
        .into()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDelete {
    Cascade,
    SetNull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub table: String,
    pub on_delete: OnDelete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub name: String,
    pub column: String,
    pub reference: Reference,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub on: Vec<String>,
    pub unique: bool,
}

impl Index {
    pub fn on(name: String, column: &str) -> Self {
        Self {
            name,
            on: vec![column.into()],
            unique: false,
        }
    }
}

impl Schema {
    pub fn new(config: &SanitizedConfig, options: Options) -> Result<Self> {
        build::schema(config, options)
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.get(name)
    }

    pub(crate) fn table_name(&self, default_name: &str) -> Option<&str> {
        self.names.get(default_name).map(String::as_str)
    }

    pub(crate) fn block_table(&self, root: &str, block: &Arc<FlattenedBlock>) -> Option<String> {
        let name = self.table_name(&format!("{root}_blocks_{}", snake_case(&block.slug)))?;
        let key = (root.to_string(), block_key(block));
        Some(match self.block_numbers.get(&key) {
            Some(number) => format!("{name}_{number}"),
            None => name.into(),
        })
    }

    pub fn constraint_path(&self, table: &str, constraint: &str) -> Option<&str> {
        let paths = self.constraints.get(table)?;
        paths
            .get(constraint)
            .or_else(|| paths.get(&constraint.replacen(&format!("{table}_"), "", 1)))
            .map(String::as_str)
    }
}

fn block_key(block: &Arc<FlattenedBlock>) -> usize {
    Arc::as_ptr(block).addr()
}
