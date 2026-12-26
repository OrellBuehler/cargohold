use std::{cell::RefCell, collections::HashMap, sync::Arc};

use cargohold_contracts::{
    DateField, Error, Field, FieldKind, FlattenedBlock, FlattenedField, Relation, Result,
    SanitizedConfig, Sort, Timezone,
};
use indexmap::IndexMap;

use crate::{
    name::snake_case,
    schema::{Column, ColumnKind, Schema, Table, is_virtual},
    versions::{collection_version_fields, global_version_fields},
};

#[derive(Clone, Debug)]
pub struct Entity {
    pub slug: String,
    pub rows: Rows,
    pub texts: Option<String>,
    pub numbers: Option<String>,
    pub relations: Option<Relations>,
}

#[derive(Clone, Debug)]
pub struct Relations {
    pub table: String,
    pub has_locale: bool,
    pub targets: IndexMap<String, Column>,
}

#[derive(Clone, Debug)]
pub struct Rows {
    pub table: String,
    pub locales: Option<String>,
    pub has_uuid: bool,
    pub has_locale: bool,
    pub fits_table: bool,
    pub fields: Vec<Node>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub field: Option<Arc<Field>>,
    pub name: String,
    pub key: String,
    pub is_localized: bool,
    pub kind: NodeKind,
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Array(Arc<Rows>),
    Blocks(Vec<BlockNode>),
    Choices(String),
    Column(Box<ColumnNode>),
    Group(Vec<Node>),
    Join(Box<JoinNode>),
    Numbers,
    Related {
        to: Option<String>,
        targets: Vec<String>,
        has_many: bool,
    },
    Texts,
}

#[derive(Clone, Debug)]
pub struct ColumnNode {
    pub column: Column,
    pub in_locales: bool,
    pub stored: Stored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    Checkbox,
    Choice,
    Date,
    DateOnly(String),
    Json,
    Number,
    Point,
    Related(String),
    RichText,
    Text,
    Varchar,
}

#[derive(Clone, Debug)]
pub struct BlockNode {
    pub slug: String,
    pub rows: Arc<Rows>,
}

#[derive(Clone, Debug)]
pub struct JoinNode {
    pub collection: Relation,
    pub on: String,
    pub default_limit: i64,
    pub default_sort: Option<Sort>,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub collections: HashMap<String, Entity>,
    pub collection_versions: HashMap<String, Entity>,
    pub globals: HashMap<String, Entity>,
    pub global_versions: HashMap<String, Entity>,
}

impl Layout {
    pub fn new(config: &SanitizedConfig, schema: &Schema) -> Result<Self> {
        let entity = |slug: &str, fields: &[FlattenedField], is_versions: bool| {
            let default_name = if is_versions {
                format!("_{}{}", snake_case(slug), schema.options.versions_suffix)
            } else {
                snake_case(slug)
            };
            let root = named(schema, &default_name)?;
            let builder = Builder {
                config,
                schema,
                root,
                blocks: RefCell::default(),
            };
            Ok::<_, Error>((slug.to_string(), builder.entity(slug, fields)?))
        };
        let mut layout = Self::default();
        for collection in &config.collections {
            let slug = &collection.slug;
            let own = entity(slug, &collection.flattened_fields, false)?;
            layout.collections.extend([own]);
            if collection.versions.is_enabled() {
                let fields = collection_version_fields(config, collection);
                let versions = entity(slug, &fields, true)?;
                layout.collection_versions.extend([versions]);
            }
        }
        for global in &config.globals {
            let slug = &global.slug;
            let own = entity(slug, &global.flattened_fields, false)?;
            layout.globals.extend([own]);
            if global.versions.is_enabled() {
                let fields = global_version_fields(config, global);
                let versions = entity(slug, &fields, true)?;
                layout.global_versions.extend([versions]);
            }
        }
        Ok(layout)
    }

    pub fn entities(&self) -> Vec<&Entity> {
        let kinds = [
            &self.collections,
            &self.collection_versions,
            &self.globals,
            &self.global_versions,
        ];
        let mut entities: Vec<_> = kinds.into_iter().flat_map(HashMap::values).collect();
        entities.sort_by(|a, b| a.rows.table.cmp(&b.rows.table));
        entities
    }
}

fn named<'a>(schema: &'a Schema, default_name: &str) -> Result<&'a str> {
    schema
        .table_name(default_name)
        .ok_or_else(|| Error::internal(format!("There is no table for {default_name}.")))
}

const ROW_COLUMNS: [&str; 5] = ["_locale", "_order", "_parentID", "_path", "_uuid"];

fn is_row(table: &Table) -> bool {
    table.columns.contains_key("_order") && table.columns.contains_key("_parentID")
}

#[derive(Clone, Copy)]
struct Place<'a> {
    table: &'a Table,
    locales: Option<&'a Table>,
    table_prefix: &'a str,
    key_prefix: &'a str,
    parent_is_localized: bool,
    in_locales: bool,
}

struct Builder<'a> {
    config: &'a SanitizedConfig,
    schema: &'a Schema,
    root: &'a str,
    blocks: RefCell<HashMap<(usize, bool), Arc<Rows>>>,
}

impl<'a> Builder<'a> {
    fn table(&self, name: &str) -> Result<&'a Table> {
        self.schema
            .table(name)
            .ok_or_else(|| Error::internal(format!("There is no table {name}.")))
    }

    fn companion(&self, table: &str, suffix: &str) -> Option<&'a Table> {
        let table = self.schema.table(&format!("{table}{suffix}"))?;
        (!is_row(table)).then_some(table)
    }

    fn entity(&self, slug: &str, fields: &[FlattenedField]) -> Result<Entity> {
        let relations = self.companion(self.root, &self.schema.options.relations_suffix);
        Ok(Entity {
            slug: slug.into(),
            rows: self.rows(self.root, fields, false)?,
            texts: self
                .companion(self.root, "_texts")
                .map(|table| table.name.clone()),
            numbers: self
                .companion(self.root, "_numbers")
                .map(|table| table.name.clone()),
            relations: relations.map(|table| Relations {
                table: table.name.clone(),
                has_locale: table.columns.contains_key("locale"),
                targets: table
                    .columns
                    .iter()
                    .filter(|(key, _)| {
                        !["id", "order", "parent", "path", "locale"].contains(&key.as_str())
                    })
                    .filter_map(|(key, column)| {
                        Some((key.strip_suffix("ID")?.to_string(), column.clone()))
                    })
                    .collect(),
            }),
        })
    }

    fn rows(
        &self,
        table: &str,
        fields: &[FlattenedField],
        parent_is_localized: bool,
    ) -> Result<Rows> {
        let table = self.table(table)?;
        let suffix = &self.schema.options.locales_suffix;
        let locales = self.companion(&table.name, suffix);
        let place = Place {
            table,
            locales,
            table_prefix: "",
            key_prefix: "",
            parent_is_localized,
            in_locales: false,
        };
        let has_locale = table.columns.contains_key("_locale");
        Ok(Rows {
            table: table.name.clone(),
            locales: locales.map(|table| table.name.clone()),
            has_uuid: is_row(table) && table.columns.contains_key("_uuid"),
            has_locale,
            fits_table: has_locale == parent_is_localized,
            fields: self.nodes(fields, place)?,
        })
    }

    fn nodes(&self, fields: &[FlattenedField], place: Place<'_>) -> Result<Vec<Node>> {
        fields
            .iter()
            .filter(|field| !is_virtual(field))
            .filter_map(|field| self.node(field, place).transpose())
            .collect()
    }

    fn node(&self, field: &FlattenedField, place: Place<'_>) -> Result<Option<Node>> {
        let Some(name) = field.name() else {
            return Ok(None);
        };
        let key = format!("{}{name}", place.key_prefix);
        if is_row(place.table) && ROW_COLUMNS.contains(&key.as_str()) {
            return Ok(None);
        }
        let table_name = format!("{}{}", place.table_prefix, snake_case(name));
        let is_localized =
            field.localized && self.config.localization.is_some() && !place.parent_is_localized;
        let parent_is_localized = place.parent_is_localized || is_localized;
        let has_many = field.has_many();
        let field_table = || named(self.schema, &format!("{}_{table_name}", place.table.name));
        let stored = match &field.kind {
            FieldKind::Checkbox(_) => Stored::Checkbox,
            FieldKind::Code(_)
            | FieldKind::Email(_)
            | FieldKind::Slug(_)
            | FieldKind::Textarea(_) => Stored::Varchar,
            FieldKind::Date(date) => self.date(field, date),
            FieldKind::Json(_) => Stored::Json,
            FieldKind::Number(_) => Stored::Number,
            FieldKind::Point(_) => Stored::Point,
            FieldKind::Radio(_) | FieldKind::Select(_) => Stored::Choice,
            FieldKind::Relationship(_) | FieldKind::Upload(_) => match field.relation_to() {
                Some(Relation::One(slug)) => Stored::Related(slug.clone()),
                _ => Stored::Related(String::new()),
            },
            FieldKind::RichText(_) => Stored::RichText,
            FieldKind::Text(_) => Stored::Text,
            FieldKind::Blocks(_) if self.schema.options.blocks_as_json => Stored::Json,
            _ => Stored::Json,
        };
        let kind = match &field.kind {
            FieldKind::Array(_) => {
                let rows = self.rows(field_table()?, &field.fields, parent_is_localized)?;
                NodeKind::Array(rows.into())
            }
            FieldKind::Blocks(_) if !self.schema.options.blocks_as_json => NodeKind::Blocks(
                field
                    .blocks
                    .iter()
                    .filter_map(|block| block.resolve(self.config))
                    .map(|block| self.block(block, parent_is_localized))
                    .collect::<Result<_>>()?,
            ),
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                let nested = Place {
                    table_prefix: &format!("{table_name}_"),
                    key_prefix: &format!("{key}_"),
                    parent_is_localized,
                    in_locales: place.in_locales || is_localized,
                    ..place
                };
                NodeKind::Group(self.nodes(&field.fields, nested)?)
            }
            FieldKind::Join(join) => NodeKind::Join(Box::new(JoinNode {
                collection: join.collection.clone(),
                on: join.on.clone(),
                default_limit: join.default_limit.unwrap_or(10),
                default_sort: join.default_sort.clone(),
            })),
            FieldKind::Number(_) if has_many => NodeKind::Numbers,
            FieldKind::Text(_) if has_many => NodeKind::Texts,
            FieldKind::Select(_) if has_many => NodeKind::Choices(field_table()?.into()),
            FieldKind::Relationship(_) | FieldKind::Upload(_)
                if has_many || field.relation_to().is_some_and(Relation::is_polymorphic) =>
            {
                let to = match field.relation_to() {
                    Some(Relation::One(slug)) => Some(slug.clone()),
                    _ => None,
                };
                let targets = field
                    .relation_to()
                    .map(Relation::collections)
                    .unwrap_or_default();
                NodeKind::Related {
                    to,
                    targets: targets.to_vec(),
                    has_many,
                }
            }
            FieldKind::Collapsible(_)
            | FieldKind::Row(_)
            | FieldKind::Tabs(_)
            | FieldKind::Ui(_) => return Ok(None),
            _ => {
                let in_locales = place.in_locales || is_localized;
                let table = place.locales.filter(|_| in_locales).unwrap_or(place.table);
                let own_key = match name {
                    "id" if is_row(place.table) && place.table.columns.contains_key("_uuid") => {
                        "_uuid"
                    }
                    _ => &key,
                };
                let column = match table.columns.get(own_key) {
                    Some(column) => column,
                    None if name == "id" => return Ok(None),
                    None => {
                        let table = &table.name;
                        let message = format!("The table {table} has no column {key}.");
                        return Err(Error::internal(message));
                    }
                };
                NodeKind::Column(Box::new(ColumnNode {
                    column: column.clone(),
                    in_locales,
                    stored,
                }))
            }
        };
        let is_value = matches!(
            kind,
            NodeKind::Choices(_) | NodeKind::Column(_) | NodeKind::Numbers | NodeKind::Texts
        );
        Ok(Some(Node {
            field: is_value.then(|| Arc::new(field.field.clone())),
            name: name.into(),
            key,
            is_localized,
            kind,
        }))
    }

    fn date(&self, field: &FlattenedField, date: &DateField) -> Stored {
        let appearance = field.admin.date.as_ref();
        let appearance = appearance.and_then(|date| date.get("pickerAppearance")?.as_str());
        if !["dayOnly", "default"].contains(&appearance.unwrap_or("default")) {
            return Stored::Date;
        }
        let shared = &self.config.admin.timezones;
        let (default, supported) = match &date.timezone {
            Some(Timezone::Enabled(true)) => {
                (&shared.default_timezone, &shared.supported_timezones)
            }
            Some(Timezone::Config(own)) => {
                let supported = if own.supported_timezones.is_empty() {
                    &shared.supported_timezones
                } else {
                    &own.supported_timezones
                };
                (&own.default_timezone, supported)
            }
            _ => return Stored::DateOnly("UTC".into()),
        };
        let only = match supported.as_slice() {
            [only] => Some(&only.value),
            _ => None,
        };
        let timezone = only.or(default.as_ref());
        Stored::DateOnly(timezone.map_or("UTC", String::as_str).into())
    }

    fn block(&self, block: &Arc<FlattenedBlock>, parent_is_localized: bool) -> Result<BlockNode> {
        let key = (Arc::as_ptr(block).addr(), parent_is_localized);
        let known = self.blocks.borrow().get(&key).cloned();
        let rows = match known {
            Some(rows) => rows,
            None => {
                let table = self
                    .schema
                    .block_table(self.root, block)
                    .ok_or_else(|| Error::internal(format!("No table for {}.", block.slug)))?;
                let rows = self.rows(&table, &block.flattened_fields, parent_is_localized)?;
                let rows = Arc::new(rows);
                self.blocks.borrow_mut().insert(key, rows.clone());
                rows
            }
        };
        Ok(BlockNode {
            slug: block.slug.clone(),
            rows,
        })
    }
}

impl Entity {
    pub fn has_field(&self, name: &str) -> bool {
        self.rows.fields.iter().any(|node| node.name == name)
    }
}

impl Rows {
    pub fn id_kind<'a>(&self, schema: &'a Schema) -> &'a ColumnKind {
        let table = schema.table(&self.table);
        let id = table.and_then(|table| table.columns.get("id"));
        id.map_or(&ColumnKind::Varchar, |id| &id.kind)
    }
}
