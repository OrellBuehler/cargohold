use cargohold_contracts::{
    DefaultValue, Error, Field, FieldKind, FlattenedField, IdType, Relation, Result,
    SanitizedCollection, SanitizedConfig, Value, Virtual,
};
use indexmap::{IndexMap, IndexSet};

use crate::name::{Names, snake_case, table_name};

#[derive(Clone, Debug)]
pub struct Schema {
    pub tables: IndexMap<String, Table>,
    pub unstored: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub indexes: Vec<Index>,
    pub relations: Option<Box<Relations>>,
    pub(crate) layout: Vec<(String, Node)>,
}

#[derive(Clone, Debug)]
pub struct Relations {
    pub table: Table,
    pub targets: IndexMap<String, usize>,
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    Column(usize),
    Group(Vec<(String, Self)>),
    Relation(RelationNode),
    UnstoredList,
    Unstored,
}

#[derive(Clone, Debug)]
pub(crate) struct RelationNode {
    pub path: String,
    pub has_many: bool,
    pub collection: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub path: String,
    pub column_type: ColumnType,
    pub not_null: bool,
    pub default: Option<ColumnDefault>,
    pub references: Option<Reference>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ColumnDefault {
    Now,
    Value(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnType {
    Boolean,
    Integer,
    Json,
    Numeric,
    Point,
    Serial,
    Timestamp,
    Varchar,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub name: String,
    pub table: String,
    pub cascades: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    pub name: String,
    pub column: String,
    pub unique: bool,
}

impl Schema {
    pub fn new(config: &SanitizedConfig) -> Result<Self> {
        let mut builder = Builder {
            config,
            names: Names::default(),
            unstored: Vec::new(),
        };
        let mut tables = IndexMap::new();
        for collection in &config.collections {
            tables.insert(collection.slug.clone(), builder.table(collection)?);
        }
        for global in &config.globals {
            builder.unstored.push(global.slug.clone());
        }
        Ok(Self {
            tables,
            unstored: builder.unstored,
        })
    }

    pub fn table(&self, slug: &str) -> Result<&Table> {
        self.tables
            .get(slug)
            .ok_or_else(|| Error::internal(format!("The collection {slug} has no table.")))
    }
}

impl Table {
    pub fn id(&self) -> &Column {
        &self.columns[0]
    }

    pub fn column(&self, path: &str) -> Option<&Column> {
        self.columns.iter().find(|column| column.path == path)
    }

    pub fn has_field(&self, path: &str) -> bool {
        let mut layout = &self.layout;
        for name in path.split('.') {
            match layout.iter().find(|(known, _)| known == name) {
                Some((_, Node::Group(nested))) => layout = nested,
                Some(_) => return true,
                None => return false,
            }
        }
        false
    }
}

struct Builder<'a> {
    config: &'a SanitizedConfig,
    names: Names,
    unstored: Vec<String>,
}

#[derive(Default)]
struct Level<'a> {
    table: &'a str,
    index_prefix: String,
    column_prefix: String,
    path_prefix: String,
}

fn collection_table_name(collection: &SanitizedCollection) -> Result<String> {
    table_name(match &collection.db_name {
        Some(name) => name.resolve(None),
        None => snake_case(&collection.slug),
    })
}

fn id_type(collection: &SanitizedCollection) -> (ColumnType, ColumnType) {
    match collection.custom_id_type {
        None => (ColumnType::Serial, ColumnType::Integer),
        Some(IdType::Number) => (ColumnType::Numeric, ColumnType::Numeric),
        Some(IdType::Text) => (ColumnType::Varchar, ColumnType::Varchar),
    }
}

fn id_column(column_type: ColumnType) -> Column {
    Column {
        not_null: true,
        ..Column::new("id", column_type)
    }
}

impl Column {
    fn new(name: impl Into<String>, column_type: ColumnType) -> Self {
        let name = name.into();
        Self {
            path: name.clone(),
            name,
            column_type,
            not_null: false,
            default: None,
            references: None,
        }
    }
}

impl Builder<'_> {
    fn table(&mut self, collection: &SanitizedCollection) -> Result<Table> {
        let name = collection_table_name(collection)?;
        let mut table = Table {
            name: name.clone(),
            columns: vec![id_column(id_type(collection).0)],
            indexes: Vec::new(),
            relations: None,
            layout: Vec::new(),
        };
        let level = Level {
            table: &name,
            index_prefix: name.clone(),
            ..Level::default()
        };
        let mut layout = vec![("id".into(), Node::Column(0))];
        let mut related = IndexSet::new();
        layout.extend(self.layout(
            &mut table,
            &mut related,
            &collection.flattened_fields,
            &level,
        )?);
        table.layout = layout;
        if !related.is_empty() {
            let relations = self.relations(&name, id_type(collection).1, related)?;
            table.relations = Some(Box::new(relations));
        }
        if collection.timestamps {
            for column in &mut table.columns {
                if matches!(column.path.as_str(), "createdAt" | "updatedAt") {
                    column.not_null = true;
                    column.default = Some(ColumnDefault::Now);
                }
            }
        }
        if !collection.sanitized_indexes.is_empty() {
            self.unstored.push(format!("{}.indexes", collection.slug));
        }
        Ok(table)
    }

    fn relations(
        &mut self,
        parent: &str,
        parent_id: ColumnType,
        related: IndexSet<String>,
    ) -> Result<Relations> {
        let name = format!("{parent}_rels");
        let mut columns = vec![
            id_column(ColumnType::Serial),
            Column::new("order", ColumnType::Integer),
            Column {
                not_null: true,
                references: Some(Reference {
                    name: self.names.foreign_key(&format!("{name}_parent")),
                    table: parent.into(),
                    cascades: true,
                }),
                ..Column::new("parent_id", parent_id)
            },
            Column {
                not_null: true,
                ..Column::new("path", ColumnType::Varchar)
            },
        ];
        let mut targets = IndexMap::new();
        for slug in related {
            let target = self.config.collection(&slug).ok_or_else(|| {
                Error::configuration(
                    "InvalidFieldRelationship",
                    format!("A field of {parent} has invalid relationship '{slug}'."),
                )
            })?;
            let table = collection_table_name(target)?;
            targets.insert(slug, columns.len());
            columns.push(Column {
                references: Some(Reference {
                    name: self.names.foreign_key(&format!("{name}_{table}")),
                    table: table.clone(),
                    cascades: true,
                }),
                ..Column::new(format!("{table}_id"), id_type(target).1)
            });
        }
        let indexes = columns[1..]
            .iter()
            .map(|column| Index {
                name: self.names.index(&format!(
                    "{name}_{}",
                    if column.name == "parent_id" {
                        "parent"
                    } else {
                        &column.name
                    }
                )),
                column: column.name.clone(),
                unique: false,
            })
            .collect();
        Ok(Relations {
            table: Table {
                name,
                columns,
                indexes,
                relations: None,
                layout: Vec::new(),
            },
            targets,
        })
    }

    fn layout(
        &mut self,
        table: &mut Table,
        related: &mut IndexSet<String>,
        fields: &[FlattenedField],
        level: &Level<'_>,
    ) -> Result<Vec<(String, Node)>> {
        let mut layout = Vec::with_capacity(fields.len());
        for field in fields {
            let is_localized = field.localized && self.config.localization.is_some();
            let Some(name) = field.name() else { continue };
            let is_virtual = !matches!(field.virtual_field, None | Some(Virtual::Unstored(false)));
            if is_virtual || (name == "id" && level.path_prefix.is_empty()) {
                continue;
            }
            let path = format!("{}{name}", level.path_prefix);
            let underscore = if name.starts_with('_') { "_" } else { "" };
            let column_name = format!("{}{underscore}{}", level.column_prefix, snake_case(name));
            if matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) && !is_localized {
                let nested = Level {
                    table: level.table,
                    index_prefix: format!("{}_{column_name}", level.table),
                    column_prefix: format!("{column_name}_"),
                    path_prefix: format!("{path}."),
                };
                let nested = self.layout(table, related, &field.fields, &nested)?;
                layout.push((name.into(), Node::Group(nested)));
                continue;
            }
            if let Some(relation) = field.relation_to()
                && !is_localized
                && (field.has_many() || relation.is_polymorphic())
            {
                related.extend(relation.collections().iter().cloned());
                let collection = match relation {
                    Relation::One(slug) => Some(slug.clone()),
                    Relation::Many(_) => None,
                };
                let node = RelationNode {
                    path,
                    has_many: field.has_many(),
                    collection,
                };
                layout.push((name.into(), Node::Relation(node)));
                continue;
            }
            let column_type = if is_localized || field.has_many() {
                None
            } else {
                self.column_type(field)?
            };
            let Some((column_type, target)) = column_type else {
                let is_list = field.has_many()
                    || matches!(field.kind, FieldKind::Array(_) | FieldKind::Blocks(_));
                self.unstored.push(format!("{}.{path}", table.name));
                layout.push((
                    name.into(),
                    if is_list {
                        Node::UnstoredList
                    } else {
                        Node::Unstored
                    },
                ));
                continue;
            };
            let is_relationship = target.is_some();
            let column = if is_relationship {
                format!("{column_name}_id")
            } else {
                column_name.clone()
            };
            if field.index || field.unique || is_relationship {
                table.indexes.push(Index {
                    name: self
                        .names
                        .index(&format!("{}_{column_name}", level.index_prefix)),
                    column: column.clone(),
                    unique: field.unique,
                });
            }
            let references = target.map(|target| Reference {
                name: self
                    .names
                    .foreign_key(&format!("{}_{column}_{target}_id", level.table)),
                table: target,
                cascades: false,
            });
            layout.push((name.into(), Node::Column(table.columns.len())));
            table.columns.push(Column {
                name: column,
                path,
                column_type,
                not_null: field.required && field.admin.condition.is_none(),
                default: match &field.default_value {
                    Some(DefaultValue::Value(value)) => Some(ColumnDefault::Value(value.clone())),
                    Some(DefaultValue::Function(_)) | None => None,
                },
                references,
            });
        }
        Ok(layout)
    }

    fn column_type(&self, field: &Field) -> Result<Option<(ColumnType, Option<String>)>> {
        let column_type = match &field.kind {
            FieldKind::Checkbox(_) => ColumnType::Boolean,
            FieldKind::Date(_) => ColumnType::Timestamp,
            FieldKind::Json(_) | FieldKind::RichText(_) => ColumnType::Json,
            FieldKind::Number(_) => ColumnType::Numeric,
            FieldKind::Point(_) => ColumnType::Point,
            FieldKind::Code(_)
            | FieldKind::Email(_)
            | FieldKind::Slug(_)
            | FieldKind::Text(_)
            | FieldKind::Textarea(_) => ColumnType::Varchar,
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                let Some(Relation::One(slug)) = field.relation_to() else {
                    return Ok(None);
                };
                let target = self.config.collection(slug).ok_or_else(|| {
                    Error::configuration(
                        "InvalidFieldRelationship",
                        format!(
                            "Field {} has invalid relationship '{slug}'.",
                            field.name().unwrap_or_default()
                        ),
                    )
                })?;
                let name = collection_table_name(target)?;
                return Ok(Some((id_type(target).1, Some(name))));
            }
            _ => return Ok(None),
        };
        Ok(Some((column_type, None)))
    }
}
