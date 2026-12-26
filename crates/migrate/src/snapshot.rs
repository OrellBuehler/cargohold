use cargohold_contracts::{Document, Error, Result, Value, js_number};
use cargohold_sql::{self as sql, ColumnDefault, ColumnKind, Schema};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, json};

use crate::statement::literal;

pub const NO_SNAPSHOT: &str = "00000000-0000-0000-0000-000000000000";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: String,
    pub dialect: String,
    pub tables: IndexMap<String, Table>,
    #[serde(default)]
    pub enums: IndexMap<String, Enum>,
    #[serde(default)]
    pub schemas: IndexMap<String, String>,
    #[serde(default)]
    pub sequences: IndexMap<String, Sequence>,
    #[serde(default)]
    pub roles: Document,
    #[serde(default)]
    pub policies: Document,
    #[serde(default)]
    pub views: IndexMap<String, View>,
    #[serde(default, rename = "_meta")]
    pub meta: Meta,
    pub id: String,
    pub prev_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub schemas: Document,
    pub tables: Document,
    pub columns: Document,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub name: String,
    pub schema: String,
    pub columns: IndexMap<String, Column>,
    pub indexes: IndexMap<String, Index>,
    pub foreign_keys: IndexMap<String, ForeignKey>,
    #[serde(default)]
    pub composite_primary_keys: IndexMap<String, PrimaryKey>,
    #[serde(default)]
    pub unique_constraints: IndexMap<String, Unique>,
    #[serde(default)]
    pub policies: IndexMap<String, Policy>,
    #[serde(default)]
    pub check_constraints: IndexMap<String, Check>,
    #[serde(default, rename = "isRLSEnabled")]
    pub is_rls_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_schema: Option<String>,
    pub primary_key: bool,
    pub not_null: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<Generated>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<Sequence>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub default: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Generated {
    #[serde(rename = "as")]
    pub expression: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub name: String,
    pub columns: Vec<IndexColumn>,
    pub is_unique: bool,
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(default)]
    pub concurrently: bool,
    #[serde(default = "btree")]
    pub method: String,
    #[serde(default)]
    pub with: Document,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexColumn {
    pub expression: String,
    pub is_expression: bool,
    pub asc: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nulls: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opclass: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKey {
    pub name: String,
    pub table_from: String,
    pub table_to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_to: Option<String>,
    pub columns_from: Vec<String>,
    pub columns_to: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_delete: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_update: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrimaryKey {
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unique {
    pub name: String,
    pub nulls_not_distinct: bool,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub name: String,
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_check: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Enum {
    pub name: String,
    pub schema: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sequence {
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub name: String,
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub increment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_with: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub name: String,
    pub schema: String,
    #[serde(default)]
    pub columns: IndexMap<String, Column>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    pub materialized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<Document>,
    pub is_existing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_no_data: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tablespace: Option<String>,
}

fn btree() -> String {
    "btree".into()
}

pub(crate) fn present<'de, D: Deserializer<'de>>(
    from: D,
) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(from).map(|value| Some(plain_number(value)))
}

pub(crate) fn plain_number(value: Value) -> Value {
    match &value {
        Value::Number(number) if number.as_i64().is_none() => {
            js_number(number.as_f64().unwrap_or_default())
        }
        _ => value,
    }
}

pub(crate) fn key(schema: &str, name: &str) -> String {
    format!("{}.{name}", or_public(schema))
}

pub(crate) fn or_public(schema: &str) -> &str {
    if schema.is_empty() { "public" } else { schema }
}

pub(crate) fn schema_name(schema: &Schema) -> &str {
    let name = schema.options.schema_name.as_deref();
    name.filter(|name| *name != "public").unwrap_or_default()
}

pub(crate) fn random_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| Error::internal(error.to_string()))?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let parts = [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ];
    Ok(parts.join("-"))
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: "7".into(),
            dialect: "postgresql".into(),
            tables: IndexMap::new(),
            enums: IndexMap::new(),
            schemas: IndexMap::new(),
            sequences: IndexMap::new(),
            roles: Document::new(),
            policies: Document::new(),
            views: IndexMap::new(),
            meta: Meta::default(),
            id: NO_SNAPSHOT.into(),
            prev_id: String::new(),
        }
    }
}

impl Snapshot {
    pub fn of(schema: &Schema, previous: &Self) -> Result<Self> {
        let mut snapshot = Self {
            id: random_id()?,
            prev_id: previous.id.clone(),
            ..Self::default()
        };
        snapshot.add(schema);
        Ok(snapshot)
    }

    pub(crate) fn renew(&mut self, previous: &Self) -> Result<()> {
        self.id = random_id()?;
        self.prev_id.clone_from(&previous.id);
        Ok(())
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let mut snapshot: Document = serde_json::from_str(text)?;
        let version = |snapshot: &Document| {
            let version = snapshot.get("version").and_then(Value::as_str);
            version.unwrap_or_default().to_string()
        };
        if version(&snapshot) == "5" {
            upgrade_to_6(&mut snapshot);
        }
        if version(&snapshot) == "6" {
            upgrade_to_7(&mut snapshot);
        }
        if version(&snapshot) != "7" {
            return Err(Error::internal(format!(
                "The snapshot has version {:?}, which is not supported.",
                version(&snapshot),
            )));
        }
        Ok(serde_json::from_value(Value::Object(snapshot))?)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    fn add(&mut self, schema: &Schema) {
        let place = schema_name(schema);
        if !place.is_empty() {
            self.schemas.insert(place.into(), place.into());
        }
        let mut add_enum = |name: &str, values: &[String]| {
            let values = Enum {
                name: name.into(),
                schema: or_public(place).into(),
                values: values.into(),
            };
            self.enums.insert(key(place, name), values);
        };
        if !schema.locales.is_empty() {
            add_enum("_locales", &schema.locales);
        }
        for table in schema.tables.values() {
            for column in table.columns.values() {
                if let ColumnKind::Enum { name, options } = &column.kind {
                    add_enum(name, options);
                }
            }
            self.tables
                .insert(key(place, &table.name), convert(table, place));
        }
    }
}

fn convert(table: &sql::Table, schema: &str) -> Table {
    let column_name = |key: &String| {
        let column = table.columns.get(key);
        column.map_or(key, |column| &column.name).clone()
    };
    let keys = table.columns.values().filter(|column| column.primary_key);
    let keys: Vec<_> = keys.map(|column| column.name.clone()).collect();
    let is_composite = keys.len() > 1;
    let columns = table.columns.values().map(|column| {
        let (kind, type_schema) = match &column.kind {
            ColumnKind::Enum { name, .. } => (name.clone(), Some(or_public(schema).into())),
            ColumnKind::Locale => ("_locales".into(), Some(or_public(schema).into())),
            ColumnKind::Serial => ("serial".into(), None),
            kind => (kind.type_name(), None),
        };
        let column = Column {
            name: column.name.clone(),
            kind,
            type_schema,
            primary_key: column.primary_key && !is_composite,
            not_null: column.not_null || column.primary_key,
            generated: column.generated.clone().map(|expression| Generated {
                expression,
                kind: "stored".into(),
            }),
            identity: None,
            default: column
                .default
                .as_ref()
                .map(|value| default(value, &column.kind)),
        };
        (column.name.clone(), column)
    });
    let indexes = table.indexes.values().map(|index| {
        let columns = index.on.iter().map(|key| {
            let expression = column_name(key);
            IndexColumn {
                is_expression: !table
                    .columns
                    .values()
                    .any(|column| column.name == expression),
                expression,
                asc: true,
                nulls: Some("last".into()),
                opclass: index.operator_class.clone(),
            }
        });
        let index = Index {
            name: index.name.clone(),
            columns: columns.collect(),
            is_unique: index.unique,
            filter: index.filter.clone(),
            concurrently: false,
            method: index.method.clone().unwrap_or_else(btree),
            with: Document::new(),
        };
        (index.name.clone(), index)
    });
    let inline = table.columns.values().filter_map(|column| {
        let reference = column.reference.as_ref()?;
        let name = format!(
            "{}_{}_{}_{}_fk",
            table.name, column.name, reference.table, reference.column
        );
        Some((name, column.name.clone(), reference))
    });
    let named = table.foreign_keys.values().map(|key| {
        let column = column_name(&key.column);
        (key.name.clone(), column, &key.reference)
    });
    let foreign_keys = inline.chain(named).map(|(name, column, reference)| {
        let foreign_key = ForeignKey {
            name: name.clone(),
            table_from: table.name.clone(),
            table_to: reference.table.clone(),
            schema_to: (!schema.is_empty()).then(|| schema.into()),
            columns_from: vec![column],
            columns_to: vec![reference.column.clone()],
            on_delete: Some(reference.on_delete.sql().into()),
            on_update: Some("no action".into()),
        };
        (name, foreign_key)
    });
    let unique_constraints = table.unique_constraints.iter().map(|(name, columns)| {
        let unique = Unique {
            name: name.clone(),
            nulls_not_distinct: false,
            columns: columns.iter().map(&column_name).collect(),
        };
        (name.clone(), unique)
    });
    let check_constraints = table.checks.iter().map(|(name, value)| {
        let check = Check {
            name: name.clone(),
            value: value.clone(),
        };
        (name.clone(), check)
    });
    let primary_key = is_composite.then(|| {
        let name = format!("{}_{}_pk", table.name, keys.join("_"));
        let key = PrimaryKey {
            name: name.clone(),
            columns: keys.clone(),
        };
        (name, key)
    });
    Table {
        name: table.name.clone(),
        schema: schema.into(),
        columns: columns.collect(),
        indexes: indexes.collect(),
        foreign_keys: foreign_keys.collect(),
        composite_primary_keys: primary_key.into_iter().collect(),
        unique_constraints: unique_constraints.collect(),
        check_constraints: check_constraints.collect(),
        ..Table::default()
    }
}

fn default(default: &ColumnDefault, kind: &ColumnKind) -> Value {
    let value = match default {
        ColumnDefault::Now => return "now()".into(),
        ColumnDefault::RandomUuid => return "gen_random_uuid()".into(),
        ColumnDefault::Sql(sql) => return sql.as_str().into(),
        ColumnDefault::Value(value) => plain_number(value.clone()),
    };
    match value {
        Value::Array(point) if *kind == ColumnKind::Geometry => {
            let point: Vec<_> = point.iter().filter_map(sql::value_text).collect();
            format!("'SRID=4326;POINT({})'", point.join(" ")).into()
        }
        Value::String(text) => literal(&text).into(),
        value if *kind == ColumnKind::Json => format!("'{value}'::jsonb").into(),
        value => value,
    }
}

fn entries(document: &mut Document, name: &str) -> Vec<(String, Value)> {
    match document.shift_remove(name) {
        Some(Value::Object(entries)) => entries.into_iter().collect(),
        _ => Vec::new(),
    }
}

fn upgrade_to_6(snapshot: &mut Document) {
    let name = |value: &Value| value["name"].as_str().unwrap_or_default().to_string();
    let tables = entries(snapshot, "tables").into_iter().map(|(_, table)| {
        let schema = table["schema"].as_str().unwrap_or_default();
        (key(schema, &name(&table)), table)
    });
    let tables: Map<_, _> = tables.collect();
    let enums = entries(snapshot, "enums").into_iter().map(|(_, value)| {
        let name = name(&value);
        let values: Vec<_> = match &value["values"] {
            Value::Object(values) => values.values().cloned().collect(),
            _ => Vec::new(),
        };
        let value = json!({ "name": name, "schema": "public", "values": values });
        (key("", &name), value)
    });
    let enums: Map<_, _> = enums.collect();
    snapshot.insert("tables".into(), tables.into());
    snapshot.insert("enums".into(), enums.into());
    snapshot.insert("version".into(), "6".into());
    snapshot.insert("dialect".into(), "postgresql".into());
}

fn upgrade_to_7(snapshot: &mut Document) {
    if let Some(Value::Object(tables)) = snapshot.get_mut("tables") {
        for table in tables.values_mut() {
            let Some(Value::Object(indexes)) = table.get_mut("indexes") else {
                continue;
            };
            for index in indexes.values_mut() {
                let columns = index["columns"].as_array().cloned().unwrap_or_default();
                let columns = columns.into_iter().map(|column| {
                    json!({
                        "expression": column,
                        "isExpression": false,
                        "asc": true,
                        "nulls": "last",
                    })
                });
                index["columns"] = columns.collect();
            }
        }
    }
    snapshot.insert("version".into(), "7".into());
}
