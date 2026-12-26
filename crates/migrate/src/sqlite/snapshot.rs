use cargohold_contracts::{Document, Error, Result, Value, document};
use cargohold_sql::{self as sql, ColumnDefault, ColumnKind, Schema};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    snapshot::{
        self, Check, ForeignKey, Generated, NO_SNAPSHOT, PrimaryKey, plain_number, present,
        random_id,
    },
    statement::literal,
};

const NOW: &str = "(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: String,
    pub dialect: String,
    pub tables: IndexMap<String, Table>,
    #[serde(default)]
    pub views: IndexMap<String, View>,
    #[serde(default)]
    pub enums: Document,
    #[serde(default, rename = "_meta")]
    pub meta: Meta,
    #[serde(default)]
    pub internal: Document,
    pub id: String,
    pub prev_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub tables: Document,
    pub columns: Document,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub name: String,
    pub columns: IndexMap<String, Column>,
    pub indexes: IndexMap<String, Index>,
    pub foreign_keys: IndexMap<String, ForeignKey>,
    #[serde(default)]
    pub composite_primary_keys: IndexMap<String, PrimaryKey>,
    #[serde(default)]
    pub unique_constraints: IndexMap<String, Unique>,
    #[serde(default)]
    pub check_constraints: IndexMap<String, Check>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub primary_key: bool,
    pub not_null: bool,
    #[serde(default)]
    pub autoincrement: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<Generated>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub default: Option<Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub name: String,
    pub columns: Vec<String>,
    pub is_unique: bool,
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unique {
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(default)]
    pub columns: IndexMap<String, Column>,
    pub name: String,
    pub is_existing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: "6".into(),
            dialect: "sqlite".into(),
            tables: IndexMap::new(),
            views: IndexMap::new(),
            enums: Document::new(),
            meta: Meta::default(),
            internal: document! { "indexes": {} },
            id: NO_SNAPSHOT.into(),
            prev_id: String::new(),
        }
    }
}

impl Snapshot {
    pub fn of(schema: &Schema, previous: &Self) -> Result<Self> {
        let tables = schema.tables.values();
        let tables: IndexMap<_, _> = tables
            .map(|table| {
                let table = convert(table, schema.options.auto_increment);
                (table.name.clone(), table)
            })
            .collect();
        let expressions = tables.values().flat_map(|table| {
            table.indexes.values().filter_map(|index| {
                let columns = index.columns.iter();
                let columns: Document = columns
                    .filter(|column| !table.columns.contains_key(*column))
                    .map(|column| (column.clone(), json!({ "isExpression": true })))
                    .collect();
                (!columns.is_empty()).then(|| (index.name.clone(), json!({ "columns": columns })))
            })
        });
        let expressions: Document = expressions.collect();
        Ok(Self {
            internal: document! { "indexes": expressions },
            tables,
            id: random_id()?,
            prev_id: previous.id.clone(),
            ..Self::default()
        })
    }

    pub(crate) fn renew(&mut self, previous: &Self) -> Result<()> {
        self.id = random_id()?;
        self.prev_id.clone_from(&previous.id);
        Ok(())
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let mut snapshot: Self = serde_json::from_str(text)?;
        if snapshot.dialect != "sqlite" || !["5", "6"].contains(&snapshot.version.as_str()) {
            return Err(Error::internal(format!(
                "The snapshot has version {:?} of {}, which is not supported for SQLite.",
                snapshot.version, snapshot.dialect,
            )));
        }
        snapshot.version = "6".into();
        Ok(snapshot)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

pub(crate) fn shared(table: &Table) -> snapshot::Table {
    let columns = table.columns.iter().map(|(name, column)| {
        let column = snapshot::Column {
            name: column.name.clone(),
            kind: column.kind.clone(),
            primary_key: column.primary_key,
            not_null: column.not_null,
            ..snapshot::Column::default()
        };
        (name.clone(), column)
    });
    let indexes = table.indexes.iter().map(|(name, index)| {
        let columns = index.columns.iter().map(|column| snapshot::IndexColumn {
            expression: column.clone(),
            is_expression: !table.columns.contains_key(column),
            asc: true,
            nulls: None,
            opclass: None,
        });
        let index = snapshot::Index {
            name: index.name.clone(),
            columns: columns.collect(),
            is_unique: index.is_unique,
            filter: index.filter.clone(),
            concurrently: false,
            method: String::new(),
            with: Document::new(),
        };
        (name.clone(), index)
    });
    let uniques = table.unique_constraints.iter().map(|(name, unique)| {
        let unique = snapshot::Unique {
            name: unique.name.clone(),
            nulls_not_distinct: false,
            columns: unique.columns.clone(),
        };
        (name.clone(), unique)
    });
    snapshot::Table {
        name: table.name.clone(),
        columns: columns.collect(),
        indexes: indexes.collect(),
        foreign_keys: table.foreign_keys.clone(),
        composite_primary_keys: table.composite_primary_keys.clone(),
        unique_constraints: uniques.collect(),
        ..snapshot::Table::default()
    }
}

fn type_name(kind: &ColumnKind) -> &str {
    match kind {
        ColumnKind::Boolean | ColumnKind::Integer | ColumnKind::Serial => "integer",
        ColumnKind::Numeric => "numeric",
        ColumnKind::Uuid => "text(36)",
        ColumnKind::Custom(name) => name,
        ColumnKind::Enum { .. }
        | ColumnKind::Geometry
        | ColumnKind::Json
        | ColumnKind::Locale
        | ColumnKind::Text
        | ColumnKind::Timestamp
        | ColumnKind::Varchar => "text",
    }
}

fn default(default: &ColumnDefault, kind: &ColumnKind) -> Option<Value> {
    let value = match default {
        ColumnDefault::Now => return Some(NOW.into()),
        ColumnDefault::RandomUuid => return None,
        ColumnDefault::Sql(sql) => return Some(sql.as_str().into()),
        ColumnDefault::Value(value) => plain_number(value.clone()),
    };
    Some(match value {
        Value::Array(point) if *kind == ColumnKind::Geometry => {
            let point = json!({ "type": "Point", "coordinates": point });
            literal(&point.to_string()).into()
        }
        Value::String(text) => literal(&text).into(),
        value @ (Value::Array(_) | Value::Object(_)) => literal(&value.to_string()).into(),
        value => value,
    })
}

fn convert(table: &sql::Table, auto_increment: bool) -> Table {
    let column_name = |key: &String| {
        let column = table.columns.get(key);
        column.map_or(key, |column| &column.name).clone()
    };
    let keys = table.columns.values().filter(|column| column.primary_key);
    let keys: Vec<_> = keys.map(|column| column.name.clone()).collect();
    let is_composite = keys.len() > 1;
    let columns = table.columns.values().map(|column| {
        let is_key = column.primary_key && !is_composite;
        let generated = column.generated.as_ref().map(|sql| Generated {
            expression: format!("({sql})"),
            kind: "stored".into(),
        });
        let converted = Column {
            name: column.name.clone(),
            kind: type_name(&column.kind).into(),
            primary_key: is_key,
            not_null: column.not_null || column.primary_key,
            autoincrement: is_key && auto_increment && column.kind == ColumnKind::Integer,
            generated,
            default: column
                .default
                .as_ref()
                .and_then(|value| default(value, &column.kind)),
        };
        (column.name.clone(), converted)
    });
    let uniques = table.unique_constraints.iter().map(|(name, columns)| {
        let index = Index {
            name: name.clone(),
            columns: columns.iter().map(&column_name).collect(),
            is_unique: true,
            filter: None,
        };
        (name.clone(), index)
    });
    let indexes = table.indexes.values().map(|index| {
        let converted = Index {
            name: index.name.clone(),
            columns: index.on.iter().map(&column_name).collect(),
            is_unique: index.unique,
            filter: index.filter.clone(),
        };
        (index.name.clone(), converted)
    });
    let inline = table.columns.values().filter_map(|column| {
        let reference = column.reference.as_ref()?;
        let name = format!(
            "{}_{}_{}_{}_fk",
            table.name, column.name, reference.table, reference.column
        );
        Some((name, column.name.clone(), reference))
    });
    let named = table
        .foreign_keys
        .values()
        .map(|key| (key.name.clone(), column_name(&key.column), &key.reference));
    let foreign_keys = inline.chain(named).map(|(name, column, reference)| {
        let foreign_key = ForeignKey {
            name: name.clone(),
            table_from: table.name.clone(),
            table_to: reference.table.clone(),
            schema_to: None,
            columns_from: vec![column],
            columns_to: vec![reference.column.clone()],
            on_delete: Some(reference.on_delete.sql().into()),
            on_update: Some("no action".into()),
        };
        (name, foreign_key)
    });
    let primary_key = is_composite.then(|| {
        let name = format!("{}_{}_pk", table.name, keys.join("_"));
        let key = PrimaryKey {
            name: name.clone(),
            columns: keys.clone(),
        };
        (name, key)
    });
    let checks = table.checks.iter().map(|(name, value)| {
        let check = Check {
            name: name.clone(),
            value: value.clone(),
        };
        (name.clone(), check)
    });
    Table {
        name: table.name.clone(),
        columns: columns.collect(),
        indexes: uniques.chain(indexes).collect(),
        foreign_keys: foreign_keys.collect(),
        composite_primary_keys: primary_key.into_iter().collect(),
        unique_constraints: IndexMap::new(),
        check_constraints: checks.collect(),
    }
}
