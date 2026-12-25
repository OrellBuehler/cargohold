use std::sync::Arc;

use cargohold_contracts::{
    DbName, DefaultValue, Error, Field, FieldKind, FlattenedBlock, FlattenedField, Relation,
    Result, SelectOption, Virtual,
};
use indexmap::IndexMap;

use super::{
    Column, ColumnDefault, ColumnKind, ForeignKey, Index, OnDelete, Reference, Table, block_key,
    build::{Builder, Draft, Root, TableUse},
};
use crate::name::snake_case;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Many {
    #[default]
    No,
    Yes,
    Indexed,
}

impl Many {
    fn add(&mut self, other: Self) {
        if other == Self::Indexed || *self == Self::No {
            *self = other;
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lists {
    pub has_localized_field: bool,
    pub has_localized_numbers: bool,
    pub has_localized_texts: bool,
    pub has_localized_relationships: bool,
    pub numbers: Many,
    pub texts: Many,
}

impl Lists {
    fn add_table(&mut self, other: &Self) {
        self.has_localized_numbers |= other.has_localized_numbers;
        self.has_localized_texts |= other.has_localized_texts;
        self.has_localized_relationships |= other.has_localized_relationships;
        self.numbers.add(other.numbers);
        self.texts.add(other.texts);
    }

    fn add_group(&mut self, other: &Self) {
        self.has_localized_field |= other.has_localized_field;
        self.has_localized_numbers |= other.has_localized_numbers;
        self.has_localized_texts |= other.has_localized_texts;
        self.has_localized_relationships |= other.has_localized_relationships;
        if other.numbers != Many::No {
            self.numbers = Many::Yes;
        }
        if other.texts != Many::No {
            self.texts = Many::Yes;
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Level {
    pub index_table: String,
    pub column_prefix: String,
    pub field_prefix: String,
    pub path_prefix: String,
    pub parent_id: ColumnKind,
    pub optional: bool,
    pub parent_is_localized: bool,
    pub group_is_localized: bool,
    pub within_localized: bool,
    pub is_nested: bool,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            index_table: String::new(),
            column_prefix: String::new(),
            field_prefix: String::new(),
            path_prefix: String::new(),
            parent_id: ColumnKind::Integer,
            optional: false,
            parent_is_localized: false,
            group_is_localized: false,
            within_localized: false,
            is_nested: false,
        }
    }
}

pub(crate) fn is_virtual(field: &Field) -> bool {
    match &field.virtual_field {
        None | Some(Virtual::Unstored(false)) => false,
        Some(Virtual::Unstored(true)) => true,
        Some(Virtual::Path(path)) => !path.is_empty(),
    }
}

fn default_value(field: &Field) -> Option<ColumnDefault> {
    match &field.default_value {
        Some(DefaultValue::Value(value)) => Some(ColumnDefault::Value(value.clone())),
        Some(DefaultValue::Function(_)) | None => None,
    }
}

struct SubTable<'a> {
    name: String,
    parent: &'a str,
    parent_id: ColumnKind,
    fields: &'a [FlattenedField],
    path: bool,
    is_localized: bool,
    parent_is_localized: bool,
    optional: bool,
}

struct SelectTable<'a> {
    field: &'a Field,
    default_name: String,
    enum_name: String,
    options: Vec<String>,
    is_localized: bool,
}

impl Builder<'_> {
    pub fn fields(
        &mut self,
        root: &mut Root<'_>,
        draft: &mut Draft,
        fields: &[FlattenedField],
        level: &Level,
    ) -> Result<Lists> {
        let mut lists = Lists::default();
        let has_localization = self.config.localization.is_some();
        for field in fields {
            let Some(name) = field.name() else { continue };
            if name == "id" || is_virtual(field) {
                continue;
            }
            let underscore = if name.starts_with('_') { "_" } else { "" };
            let own_name = snake_case(name);
            let column_name = format!("{}{underscore}{own_name}", level.column_prefix);
            let key = format!("{}{name}", level.field_prefix);
            let is_localized = field.localized && has_localization && !level.parent_is_localized;
            let has_many = field.has_many();
            let is_table = match field.kind {
                FieldKind::Array(_) => true,
                FieldKind::Blocks(_) => !self.options.blocks_as_json,
                _ => false,
            };
            let in_locales = (is_localized || level.group_is_localized) && !is_table && !has_many;
            lists.has_localized_field |= in_locales;
            let is_relationship = field.relation_to().is_some();
            let is_polymorphic = field.relation_to().is_some_and(Relation::is_polymorphic);
            if (field.unique || field.index || is_relationship)
                && !matches!(
                    field.kind,
                    FieldKind::Array(_) | FieldKind::Blocks(_) | FieldKind::Group(_)
                )
                && !has_many
                && !is_polymorphic
            {
                let unique = field.unique && !root.versions;
                if unique {
                    let path = format!("{}{name}", level.path_prefix);
                    self.add_constraint(root.name, format!("{column_name}_idx"), path);
                }
                let index = self.index_name(&format!("{}_{column_name}", level.index_table));
                let mut on = vec![key.clone()];
                if is_localized {
                    on.push("_locale".into());
                }
                let indexes = if in_locales {
                    &mut draft.locale_indexes
                } else {
                    &mut draft.table.indexes
                };
                indexes.insert(
                    index.clone(),
                    Index {
                        name: index,
                        on,
                        unique,
                    },
                );
            }
            let within_localized =
                is_localized || level.within_localized || level.group_is_localized;
            let condition = field.admin.condition.is_some();
            let kind = match &field.kind {
                FieldKind::Array(array) => {
                    let table = self.field_table(
                        &format!("{}_{own_name}", level.index_table),
                        array.db_name.as_ref(),
                        &level.index_table,
                        root.versions,
                    )?;
                    let sub_table = SubTable {
                        name: table,
                        parent: &draft.table.name,
                        parent_id: level.parent_id.clone(),
                        fields: &field.fields,
                        path: false,
                        is_localized: within_localized,
                        parent_is_localized: level.parent_is_localized || is_localized,
                        optional: condition || level.optional,
                    };
                    lists.add_table(&self.sub_table(root, sub_table)?);
                    continue;
                }
                FieldKind::Blocks(_) if !self.options.blocks_as_json => {
                    for block in &field.blocks {
                        let Some(block) = block.resolve(self.config) else {
                            return Err(Error::internal(format!(
                                "The block {} does not exist.",
                                block.slug()
                            )));
                        };
                        let nested = Level {
                            optional: condition || level.optional,
                            within_localized,
                            ..level.clone()
                        };
                        if let Some(nested) = self.block(root, block, is_localized, &nested)? {
                            lists.add_table(&nested);
                        }
                    }
                    continue;
                }
                FieldKind::Group(_) | FieldKind::Tab(_) => {
                    let nested = Level {
                        index_table: format!("{}_{column_name}", draft.table.name),
                        column_prefix: format!("{column_name}_"),
                        field_prefix: format!("{key}_"),
                        path_prefix: format!("{key}."),
                        optional: condition || level.optional,
                        parent_is_localized: level.parent_is_localized || is_localized,
                        group_is_localized: is_localized || level.group_is_localized,
                        within_localized: level.within_localized || is_localized,
                        ..level.clone()
                    };
                    lists.add_group(&self.fields(root, draft, &field.fields, &nested)?);
                    continue;
                }
                FieldKind::Radio(kind) => {
                    let custom = kind.enum_name.as_ref().or(kind.db_name.as_ref());
                    self.enumeration(level, &own_name, custom, &kind.options)?
                }
                FieldKind::Select(kind) => {
                    let custom = kind.enum_name.as_ref().or(kind.db_name.as_ref());
                    let enumeration = self.enumeration(level, &own_name, custom, &kind.options)?;
                    if let (true, ColumnKind::Enum { name, options }) = (has_many, &enumeration) {
                        let select = SelectTable {
                            field,
                            default_name: format!("{}_{own_name}", level.index_table),
                            enum_name: name.clone(),
                            options: options.clone(),
                            is_localized: within_localized,
                        };
                        self.select_table(root, &draft.table.name, level, select)?;
                        continue;
                    }
                    enumeration
                }
                FieldKind::Number(_) if has_many => {
                    lists.has_localized_numbers |= within_localized;
                    lists.numbers.add(self.list(field)?);
                    continue;
                }
                FieldKind::Text(_) if has_many => {
                    lists.has_localized_texts |= within_localized;
                    lists.texts.add(self.list(field)?);
                    continue;
                }
                FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                    let relation = field.relation_to().cloned().unwrap_or_default();
                    if has_many || is_polymorphic {
                        for slug in relation.collections() {
                            root.relationships.insert(slug.clone());
                            if field.unique && !root.versions && !level.is_nested {
                                root.unique_relationships.insert(slug.clone());
                            }
                        }
                        lists.has_localized_relationships |= is_localized || level.within_localized;
                        continue;
                    }
                    let collection = self.related(&relation.collections()[0])?;
                    let column = Column {
                        reference: Some(Reference {
                            table: self.collection_table(collection)?,
                            on_delete: OnDelete::SetNull,
                        }),
                        not_null: field.required && !level.optional && !condition,
                        ..Column::new(format!("{column_name}_id"), self.related_id(collection))
                    };
                    draft.columns(in_locales).insert(key, column);
                    continue;
                }
                FieldKind::Checkbox(_) => ColumnKind::Boolean,
                FieldKind::Date(_) => ColumnKind::Timestamp,
                FieldKind::Blocks(_) | FieldKind::Json(_) | FieldKind::RichText(_) => {
                    ColumnKind::Json
                }
                FieldKind::Number(_) => ColumnKind::Numeric,
                FieldKind::Point(_) => ColumnKind::Geometry,
                FieldKind::Code(_)
                | FieldKind::Email(_)
                | FieldKind::Slug(_)
                | FieldKind::Text(_)
                | FieldKind::Textarea(_) => ColumnKind::Varchar,
                FieldKind::Collapsible(_)
                | FieldKind::Join(_)
                | FieldKind::Row(_)
                | FieldKind::Tabs(_)
                | FieldKind::Ui(_) => continue,
            };
            let column = Column {
                default: default_value(field),
                not_null: field.required && !level.optional && !condition,
                ..Column::new(column_name, kind)
            };
            draft.columns(in_locales).insert(key, column);
        }
        Ok(lists)
    }

    fn list(&self, field: &Field) -> Result<Many> {
        if field.unique {
            return Err(Error::configuration(
                "InvalidConfiguration",
                format!(
                    "Unique is not supported in Postgres for hasMany {} fields.",
                    field.kind.type_name()
                ),
            ));
        }
        Ok(if field.index {
            Many::Indexed
        } else {
            Many::Yes
        })
    }

    fn enumeration(
        &mut self,
        level: &Level,
        own_name: &str,
        custom: Option<&DbName>,
        options: &[SelectOption],
    ) -> Result<ColumnKind> {
        let default_name = format!("enum_{}_{own_name}", level.index_table);
        let name = self.name(&default_name, custom, Some(&level.index_table));
        Ok(ColumnKind::Enum {
            name: crate::name::checked(name)?,
            options: options.iter().map(|option| option.value().into()).collect(),
        })
    }

    fn select_table(
        &mut self,
        root: &Root<'_>,
        parent: &str,
        level: &Level,
        select: SelectTable<'_>,
    ) -> Result<()> {
        let (db_name, has_enum_name) = match &select.field.kind {
            FieldKind::Select(kind) => (kind.db_name.as_ref(), kind.enum_name.is_some()),
            _ => (None, false),
        };
        let name = self.field_table(
            &select.default_name,
            db_name,
            &level.index_table,
            root.versions,
        )?;
        let enum_name = if db_name.is_some() && !has_enum_name {
            self.fit(&format!("enum_{name}"), "")
        } else {
            select.enum_name
        };
        let mut columns = IndexMap::from([
            (
                "order".into(),
                Column::required("order", ColumnKind::Integer),
            ),
            (
                "parent".into(),
                Column::required("parent_id", level.parent_id.clone()),
            ),
            (
                "value".into(),
                Column::new(
                    "value",
                    ColumnKind::Enum {
                        name: enum_name,
                        options: select.options,
                    },
                ),
            ),
        ]);
        let mut indexed = vec![("orderIdx", "order"), ("parentIdx", "parent")];
        if select.is_localized {
            columns.insert(
                "locale".into(),
                Column::required("locale", ColumnKind::Locale),
            );
            indexed.push(("localeIdx", "locale"));
        }
        if select.field.index {
            indexed.push(("value", "value"));
        }
        columns.insert("id".into(), self.id_column(&[]).0);
        let indexes = indexed.into_iter().map(|(key, column)| {
            let index = self.fit(&format!("{name}_{column}"), "_idx");
            (key.into(), Index::on(index, column))
        });
        let table = Table {
            indexes: indexes.collect(),
            foreign_keys: IndexMap::from([(
                "parentFk".into(),
                ForeignKey {
                    name: self.fit(&format!("{name}_parent"), "_fk"),
                    column: "parent".into(),
                    reference: Reference {
                        table: parent.into(),
                        on_delete: OnDelete::Cascade,
                    },
                },
            )]),
            columns,
            name,
        };
        self.track(&table.name, TableUse::Field);
        self.schema.tables.insert(table.name.clone(), table);
        Ok(())
    }

    fn sub_table(&mut self, root: &mut Root<'_>, sub_table: SubTable<'_>) -> Result<Lists> {
        let SubTable { name, fields, .. } = sub_table;
        let has_row_id = fields.iter().any(|field| field.name() == Some("id"));
        let mut columns: IndexMap<String, Column> = IndexMap::from([
            (
                "_order".into(),
                Column::required("_order", ColumnKind::Integer),
            ),
            (
                "_parentID".into(),
                Column::required("_parent_id", sub_table.parent_id),
            ),
        ]);
        let mut indexed = vec![
            ("_orderIdx", "_order", "_order"),
            ("_parentIDIdx", "_parentID", "_parent_id"),
        ];
        if sub_table.path {
            columns.insert("_path".into(), Column::required("_path", ColumnKind::Text));
            indexed.push(("_pathIdx", "_path", "_path"));
        }
        let mut indexes: IndexMap<String, Index> = IndexMap::new();
        for (key, column, suffix) in indexed {
            let index = self.fit(&format!("{name}{suffix}"), "_idx");
            indexes.insert(key.into(), Index::on(index, column));
        }
        if has_row_id && !sub_table.path && !root.versions {
            let on: &[&str] = if sub_table.is_localized {
                &["_parentID", "_locale", "_uuid"]
            } else {
                &["_parentID", "_uuid"]
            };
            indexes.insert(
                "_parentUUIDIdx".into(),
                Index {
                    name: self.fit(&name, "_parent_uuid_idx"),
                    on: on.iter().map(|&column| column.into()).collect(),
                    unique: true,
                },
            );
        }
        if sub_table.is_localized {
            columns.insert(
                "_locale".into(),
                Column::required("_locale", ColumnKind::Locale),
            );
            let index = self.fit(&format!("{name}_locale"), "_idx");
            indexes.insert("_localeIdx".into(), Index::on(index, "_locale"));
        }
        let (id_column, id) = self.id_column(&[]);
        columns.insert("id".into(), id_column);
        let foreign_key = ForeignKey {
            name: self.fit(&format!("{name}_parent_id"), "_fk"),
            column: "_parentID".into(),
            reference: Reference {
                table: sub_table.parent.into(),
                on_delete: OnDelete::Cascade,
            },
        };
        let mut draft = Draft {
            table: Table {
                name: name.clone(),
                columns,
                foreign_keys: IndexMap::from([("_parentIDFk".into(), foreign_key)]),
                indexes,
            },
            locale_columns: IndexMap::new(),
            locale_indexes: IndexMap::new(),
        };
        let level = Level {
            index_table: name.clone(),
            parent_id: id.clone(),
            optional: sub_table.optional,
            parent_is_localized: sub_table.parent_is_localized,
            within_localized: sub_table.is_localized,
            is_nested: true,
            ..Level::default()
        };
        let stored_id = has_row_id.then(|| row_id_field(fields)).flatten();
        let fields: Vec<_> = match stored_id {
            Some(stored) => fields
                .iter()
                .map(|field| match field.name() {
                    Some("id") => stored.clone(),
                    _ => field.clone(),
                })
                .collect(),
            None => fields.to_vec(),
        };
        let lists = self.fields(root, &mut draft, &fields, &level)?;
        self.track(&name, TableUse::Field);
        self.finish(draft, lists.has_localized_field, &id);
        Ok(Lists {
            has_localized_field: false,
            ..lists
        })
    }

    fn block(
        &mut self,
        root: &mut Root<'_>,
        block: &Arc<FlattenedBlock>,
        is_localized: bool,
        level: &Level,
    ) -> Result<Option<Lists>> {
        let mut name = self.field_table(
            &format!("{}_blocks_{}", root.name, snake_case(&block.slug)),
            block.db_name.as_ref(),
            root.name,
            root.versions,
        )?;
        let is_known = root.blocks.contains_key(&name);
        if is_known && !self.is_identical(block, &name, level) {
            let number = root.blocks.entry(name.clone()).or_default();
            *number += 1;
            let number = *number;
            self.number_block(root.name, block_key(block), number);
            name = format!("{name}_{number}");
        } else {
            root.blocks.entry(name.clone()).or_insert(1);
        }
        if self.schema.tables.contains_key(&name) {
            return Ok(None);
        }
        let parent = root.name;
        let sub_table = SubTable {
            name,
            parent,
            parent_id: root.id.clone(),
            fields: &block.flattened_fields,
            path: true,
            is_localized: level.within_localized,
            parent_is_localized: level.parent_is_localized || is_localized,
            optional: level.optional,
        };
        self.sub_table(root, sub_table).map(Some)
    }

    fn is_identical(&self, block: &FlattenedBlock, name: &str, level: &Level) -> bool {
        let Some(table) = self.schema.tables.get(name) else {
            return false;
        };
        let locales = self
            .schema
            .tables
            .get(&format!("{name}{}", self.options.locales_suffix));
        let is_localized = level.within_localized;
        let mut names = Vec::new();
        block_columns(
            &block.fields,
            self.config.localization.is_some(),
            level.parent_is_localized || is_localized,
            "",
            &mut names,
        );
        let has_all = names.iter().all(|(name, is_localized)| {
            let table = locales.filter(|_| *is_localized).unwrap_or(table);
            table.columns.contains_key(name)
        });
        has_all && !names.is_empty() && is_localized == table.columns.contains_key("_locale")
    }
}

impl Draft {
    fn columns(&mut self, in_locales: bool) -> &mut IndexMap<String, Column> {
        if in_locales {
            &mut self.locale_columns
        } else {
            &mut self.table.columns
        }
    }
}

fn row_id_field(fields: &[FlattenedField]) -> Option<FlattenedField> {
    let mut id = fields
        .iter()
        .find(|field| field.name() == Some("id"))?
        .clone();
    id.field.name = Some("_uuid".into());
    Some(id)
}

fn block_columns(
    fields: &[Field],
    has_localization: bool,
    parent_is_localized: bool,
    prefix: &str,
    names: &mut Vec<(String, bool)>,
) {
    for field in fields {
        if field.has_many() || field.relation_to().is_some() {
            continue;
        }
        let is_localized = field.localized && has_localization;
        match &field.kind {
            FieldKind::Array(_) | FieldKind::Blocks(_) | FieldKind::Ui(_) => {}
            FieldKind::Collapsible(_) | FieldKind::Group(_) | FieldKind::Row(_) => {
                let prefix = match field.name() {
                    Some(name) => format!("{prefix}{name}_"),
                    None => prefix.into(),
                };
                let parent = parent_is_localized || is_localized;
                block_columns(field.fields(), has_localization, parent, &prefix, names);
            }
            FieldKind::Tabs(tabs) => {
                for tab in &tabs.tabs {
                    match tab.name() {
                        Some(name) => names.push((name.into(), tab.localized && has_localization)),
                        None => {
                            let parent = parent_is_localized || (tab.localized && has_localization);
                            let fields = tab.fields();
                            block_columns(fields, has_localization, parent, prefix, names);
                        }
                    }
                }
            }
            _ => {
                if let Some(name) = field.name() {
                    let is_localized = is_localized && !parent_is_localized;
                    names.push((format!("{prefix}{name}"), is_localized));
                }
            }
        }
    }
}
