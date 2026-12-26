mod build;
mod fields;

use std::{collections::HashMap, fmt, sync::Arc};

use cargohold_contracts::{Error, FlattenedBlock, Result, SanitizedConfig, Value};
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

type ChangeSchema = dyn Fn(&mut Schema) -> Result<()> + Send + Sync;

#[derive(Clone)]
pub struct SchemaHook(pub Arc<ChangeSchema>);

impl fmt::Debug for SchemaHook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SchemaHook")
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub dialect: Dialect,
    pub id: IdColumn,
    pub auto_increment: bool,
    pub locales_suffix: String,
    pub relations_suffix: String,
    pub versions_suffix: String,
    pub blocks_as_json: bool,
    pub schema_name: Option<String>,
    pub schema_hooks: Vec<SchemaHook>,
}

impl Options {
    pub fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            id: IdColumn::default(),
            auto_increment: false,
            locales_suffix: "_locales".into(),
            relations_suffix: "_rels".into(),
            versions_suffix: "_v".into(),
            blocks_as_json: false,
            schema_name: None,
            schema_hooks: Vec::new(),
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
    pub unique_constraints: IndexMap<String, Vec<String>>,
    pub checks: IndexMap<String, String>,
}

impl Table {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn set_column(&mut self, column: Column) -> &mut Self {
        let mut known = self.columns.values_mut();
        match known.find(|known| known.name == column.name) {
            Some(known) => *known = column,
            None => {
                self.columns.insert(column.name.clone(), column);
            }
        }
        self
    }

    pub fn add_index(&mut self, index: Index) -> &mut Self {
        self.indexes.insert(index.name.clone(), index);
        self
    }

    pub fn add_unique(
        &mut self,
        name: impl Into<String>,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        let columns = columns.into_iter().map(Into::into).collect();
        self.unique_constraints.insert(name.into(), columns);
        self
    }

    pub fn add_check(&mut self, name: impl Into<String>, sql: impl Into<String>) -> &mut Self {
        self.checks.insert(name.into(), sql.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnKind,
    pub not_null: bool,
    pub primary_key: bool,
    pub default: Option<ColumnDefault>,
    pub generated: Option<String>,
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
            generated: None,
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

    pub fn primary_key(mut self) -> Self {
        self.primary_key = true;
        self
    }

    pub fn not_null(mut self) -> Self {
        self.not_null = true;
        self
    }

    pub fn default(mut self, default: ColumnDefault) -> Self {
        self.default = Some(default);
        self
    }

    pub fn generated(mut self, sql: impl Into<String>) -> Self {
        self.generated = Some(sql.into());
        self
    }

    pub fn references(
        mut self,
        table: impl Into<String>,
        column: impl Into<String>,
        on_delete: OnDelete,
    ) -> Self {
        self.reference = Some(Reference {
            table: table.into(),
            column: column.into(),
            on_delete,
        });
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColumnDefault {
    Now,
    RandomUuid,
    Sql(String),
    Value(Value),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Boolean,
    Custom(String),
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
    pub fn custom(name: impl Into<String>) -> Self {
        Self::Custom(name.into())
    }

    pub(crate) fn is_vector(&self) -> bool {
        matches!(self, Self::Custom(name) if name.starts_with("vector") || name.starts_with("halfvec"))
    }

    pub fn type_name(&self) -> String {
        match self {
            Self::Boolean => "boolean",
            Self::Custom(name) => return name.clone(),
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
    NoAction,
    Restrict,
    SetNull,
}

impl OnDelete {
    pub fn sql(self) -> &'static str {
        match self {
            Self::Cascade => "cascade",
            Self::NoAction => "no action",
            Self::Restrict => "restrict",
            Self::SetNull => "set null",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub table: String,
    pub column: String,
    pub on_delete: OnDelete,
}

impl Reference {
    pub(crate) fn id_of(table: impl Into<String>, on_delete: OnDelete) -> Self {
        Self {
            table: table.into(),
            column: "id".into(),
            on_delete,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub name: String,
    pub column: String,
    pub reference: Reference,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub on: Vec<String>,
    pub unique: bool,
    pub method: Option<String>,
    pub operator_class: Option<String>,
    pub filter: Option<String>,
}

impl Index {
    pub fn new(name: impl Into<String>, on: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            name: name.into(),
            on: on.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }

    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.method = Some(method.into());
        self
    }

    pub fn operator_class(mut self, name: impl Into<String>) -> Self {
        self.operator_class = Some(name.into());
        self
    }

    pub fn filter(mut self, sql: impl Into<String>) -> Self {
        self.filter = Some(sql.into());
        self
    }
}

impl Schema {
    pub fn new(config: &SanitizedConfig, options: Options) -> Result<Self> {
        let hooks = options.schema_hooks.clone();
        let mut schema = build::schema(config, options)?;
        for SchemaHook(change) in hooks {
            change(&mut schema)?;
        }
        Ok(schema)
    }

    pub fn add_table(&mut self, name: impl Into<String>) -> &mut Table {
        let name = name.into();
        let table = self.tables.entry(name.clone());
        table.or_insert_with(|| Table::new(name))
    }

    pub fn table_mut(&mut self, name: &str) -> Result<&mut Table> {
        let table = self.tables.get_mut(name);
        table.ok_or_else(|| Error::internal(format!("The table {name} does not exist.")))
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.get(name)
    }

    pub fn table_name(&self, default_name: &str) -> Option<&str> {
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
