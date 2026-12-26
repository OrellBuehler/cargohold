use std::{
    collections::{BTreeSet, HashMap, HashSet},
    mem::take,
};

use cargohold_contracts::{
    DbName, Drafts, Error, FieldKind, FlattenedField, IdType, Result, SanitizedCollection,
    SanitizedConfig, SanitizedIndex,
};
use indexmap::{IndexMap, IndexSet};

use super::{
    Column, ColumnDefault, ColumnKind, Dialect, ForeignKey, IdColumn, Index, OnDelete, Options,
    Reference, Schema, Table,
    fields::{Level, Lists, Many},
};
use crate::{
    name::{checked, exceeds_limit, fit, numbered, snake_case, unique, with_suffix},
    versions::{
        collection_drafts, collection_version_fields, global_drafts, global_version_fields,
        version_indexes,
    },
};

const MAX_PASSES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TableUse {
    Companion,
    Field,
    Root,
}

pub(super) struct Builder<'a> {
    pub config: &'a SanitizedConfig,
    pub options: &'a Options,
    pub schema: Schema,
    replacements: &'a HashMap<String, String>,
    uses: HashMap<String, TableUse>,
    clashes: BTreeSet<String>,
    indexes: HashSet<String>,
    foreign_keys: HashSet<String>,
}

pub(super) struct Root<'a> {
    pub name: &'a str,
    pub id: ColumnKind,
    pub versions: bool,
    pub relationships: IndexSet<String>,
    pub unique_relationships: HashSet<String>,
    pub blocks: HashMap<String, usize>,
}

struct RootTable<'a> {
    name: String,
    fields: &'a [FlattenedField],
    drafts: Option<&'a Drafts>,
    timestamps: bool,
    versions: bool,
    compound_indexes: &'a [SanitizedIndex],
    filename_index: &'a [String],
}

pub(super) struct Draft {
    pub table: Table,
    pub locale_columns: IndexMap<String, Column>,
    pub locale_indexes: IndexMap<String, Index>,
}

pub(super) fn schema(config: &SanitizedConfig, options: Options) -> Result<Schema> {
    let mut replacements = HashMap::new();
    let mut seen = HashSet::new();
    for _ in 0..MAX_PASSES {
        let mut builder = Builder {
            config,
            options: &options,
            schema: Schema {
                options: options.clone(),
                tables: IndexMap::new(),
                locales: locales(config),
                constraints: HashMap::new(),
                names: HashMap::new(),
                block_numbers: HashMap::new(),
            },
            replacements: &replacements,
            uses: HashMap::new(),
            clashes: BTreeSet::new(),
            indexes: HashSet::new(),
            foreign_keys: HashSet::new(),
        };
        builder.build()?;
        if builder.clashes.is_empty() {
            builder.name_row_id_indexes();
            let schema = builder.schema;
            check_truncated_names(&schema)?;
            return Ok(schema);
        }
        let clashes = take(&mut builder.clashes);
        for table in builder.schema.tables.values() {
            seen.insert(table.name.clone());
            seen.extend(
                table
                    .columns
                    .values()
                    .filter_map(|column| match &column.kind {
                        ColumnKind::Enum { name, .. } => Some(name.clone()),
                        _ => None,
                    }),
            );
        }
        for clash in clashes {
            let replacement = free_name(&clash, &seen);
            seen.insert(replacement.clone());
            replacements.insert(clash, replacement);
        }
    }
    Err(Error::internal(
        "Could not give distinct names to some tables. Set a custom dbName on the fields that create them.",
    ))
}

fn locales(config: &SanitizedConfig) -> Vec<String> {
    config
        .localization
        .as_ref()
        .map_or_else(Vec::new, |localization| {
            let locales = localization.locales.iter();
            locales.map(|locale| locale.code.clone()).collect()
        })
}

fn free_name(clash: &str, seen: &HashSet<String>) -> String {
    let is_taken = |candidate: &str| {
        seen.iter().any(|name| {
            name.strip_prefix(candidate)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        })
    };
    let mut candidate = with_suffix(clash, "_field");
    let mut number = 2;
    while is_taken(&candidate) {
        candidate = with_suffix(clash, &format!("_field_{number}"));
        number += 1;
    }
    candidate
}

fn check_truncated_names(schema: &Schema) -> Result<()> {
    if schema.options.dialect != Dialect::Postgres {
        return Ok(());
    }
    fn check<'a>(names: impl Iterator<Item = &'a str>, collisions: &mut Vec<String>) {
        let mut seen: HashMap<String, &str> = HashMap::new();
        for name in names {
            let short = name
                .chars()
                .take(crate::name::MAX_LENGTH)
                .collect::<String>();
            if let Some(existing) = seen.get(&short) {
                if *existing != name {
                    collisions.push(format!(
                        "\"{existing}\" and \"{name}\" both become \"{short}\""
                    ));
                }
            } else {
                seen.insert(short, name);
            }
        }
    }
    let mut collisions = Vec::new();
    let tables = || schema.tables.values();
    check(tables().map(|table| table.name.as_str()), &mut collisions);
    for table in tables() {
        check(
            table.columns.values().map(|column| column.name.as_str()),
            &mut collisions,
        );
    }
    let indexes = tables().flat_map(|table| table.indexes.values());
    check(indexes.map(|index| index.name.as_str()), &mut collisions);
    let foreign_keys = tables().flat_map(|table| table.foreign_keys.values());
    check(foreign_keys.map(|key| key.name.as_str()), &mut collisions);
    if collisions.is_empty() {
        return Ok(());
    }
    Err(Error::internal(format!(
        "Multiple identifiers exceed Postgres's {}-character limit and truncate to the same name, which Postgres cannot create: {}. Use the dbName property to give them shorter, distinct names.",
        crate::name::MAX_LENGTH,
        collisions.join("; ")
    )))
}

fn serial_id() -> Column {
    Column::primary(ColumnKind::Serial)
}

fn cascade(table: &str) -> Reference {
    Reference::id_of(table, OnDelete::Cascade)
}

fn now(name: &str) -> Column {
    Column {
        default: Some(ColumnDefault::Now),
        ..Column::required(name, ColumnKind::Timestamp)
    }
}

impl<'a> Builder<'a> {
    fn build(&mut self) -> Result<()> {
        let config = self.config;
        for collection in &config.collections {
            self.collection_table(collection)?;
            if collection.versions.is_enabled() {
                self.version_table(&collection.slug, collection.db_name.as_ref())?;
            }
        }
        for collection in &config.collections {
            let name = self.collection_table(collection)?;
            let upload = collection.upload.get();
            self.root(RootTable {
                name,
                fields: &collection.flattened_fields,
                drafts: collection_drafts(collection),
                timestamps: collection.timestamps,
                versions: false,
                compound_indexes: &collection.sanitized_indexes,
                filename_index: upload.map_or(&[], |upload| &upload.filename_compound_index),
            })?;
            if collection.versions.is_enabled() {
                let name = self.version_table(&collection.slug, collection.db_name.as_ref())?;
                self.root(RootTable {
                    name,
                    fields: &collection_version_fields(config, collection),
                    drafts: collection_drafts(collection),
                    timestamps: true,
                    versions: true,
                    compound_indexes: &version_indexes(&collection.sanitized_indexes),
                    filename_index: &[],
                })?;
            }
        }
        for global in &config.globals {
            let name = self.name(&snake_case(&global.slug), global.db_name.as_ref(), None);
            self.root(RootTable {
                name,
                fields: &global.flattened_fields,
                drafts: global_drafts(global),
                timestamps: false,
                versions: false,
                compound_indexes: &[],
                filename_index: &[],
            })?;
            if global.versions.is_enabled() {
                let name = self.version_table(&global.slug, global.db_name.as_ref())?;
                self.root(RootTable {
                    name,
                    fields: &global_version_fields(config, global),
                    drafts: global_drafts(global),
                    timestamps: true,
                    versions: true,
                    compound_indexes: &[],
                    filename_index: &[],
                })?;
            }
        }
        Ok(())
    }

    pub fn collection_table(&mut self, collection: &SanitizedCollection) -> Result<String> {
        checked(self.name(
            &snake_case(&collection.slug),
            collection.db_name.as_ref(),
            None,
        ))
    }

    fn version_table(&mut self, slug: &str, custom: Option<&DbName>) -> Result<String> {
        let suffix = &self.options.versions_suffix;
        let name = match custom {
            Some(custom) => format!("_{}{suffix}", custom.resolve(None)),
            None => format!("_{}{suffix}", snake_case(slug)),
        };
        let default_name = format!("_{}{suffix}", snake_case(slug));
        self.schema.names.insert(default_name, name.clone());
        checked(name)
    }

    pub fn name(
        &mut self,
        default_name: &str,
        custom: Option<&DbName>,
        parent: Option<&str>,
    ) -> String {
        let name = match custom {
            Some(custom) => custom.resolve(parent),
            None => default_name.into(),
        };
        self.schema.names.insert(default_name.into(), name.clone());
        name
    }

    pub fn field_table(
        &mut self,
        default_name: &str,
        custom: Option<&DbName>,
        parent: &str,
        versions: bool,
    ) -> Result<String> {
        let mut name = match custom.map(|custom| custom.resolve(Some(parent))) {
            Some(custom) if versions => format!("_{custom}{}", self.options.versions_suffix),
            Some(custom) => custom,
            None => default_name.into(),
        };
        if let Some(replacement) = self.replacements.get(&name) {
            name.clone_from(replacement);
        }
        self.schema.names.insert(default_name.into(), name.clone());
        checked(name)
    }

    pub fn index_name(&mut self, name: &str) -> String {
        self.free_index_name(name, "_idx")
    }

    fn free_index_name(&mut self, name: &str, suffix: &str) -> String {
        let name = numbered(name, suffix, |candidate| {
            self.indexes.contains(candidate) || self.schema.tables.contains_key(candidate)
        });
        self.indexes.insert(name.clone());
        name
    }

    fn foreign_key(&mut self, name: &str, column: &str, table: &str) -> ForeignKey {
        ForeignKey {
            name: unique(&mut self.foreign_keys, name, "_fk"),
            column: column.into(),
            reference: cascade(table),
        }
    }

    pub fn fit(&self, name: &str, suffix: &str) -> String {
        fit(self.options.dialect, name, suffix)
    }

    pub fn id_column(&self, fields: &[FlattenedField]) -> (Column, ColumnKind) {
        let own = fields.iter().find(|field| field.name() == Some("id"));
        match own.map(|field| &field.kind) {
            Some(FieldKind::Number(_)) => {
                return (Column::primary(ColumnKind::Numeric), ColumnKind::Numeric);
            }
            Some(FieldKind::Text(_)) => {
                return (Column::primary(ColumnKind::Varchar), ColumnKind::Varchar);
            }
            _ => {}
        }
        match self.options.id {
            IdColumn::Serial if self.options.dialect == Dialect::Sqlite => {
                (Column::primary(ColumnKind::Integer), ColumnKind::Integer)
            }
            IdColumn::Serial => (serial_id(), ColumnKind::Integer),
            IdColumn::Uuid => (
                Column {
                    default: Some(ColumnDefault::RandomUuid),
                    ..Column::primary(ColumnKind::Uuid)
                },
                ColumnKind::Uuid,
            ),
            IdColumn::UuidV7 => (Column::primary(ColumnKind::Uuid), ColumnKind::Uuid),
        }
    }

    pub fn related_id(&self, collection: &SanitizedCollection) -> ColumnKind {
        match collection.custom_id_type {
            Some(IdType::Number) => ColumnKind::Numeric,
            Some(IdType::Text) => ColumnKind::Varchar,
            None if self.options.id == IdColumn::Serial => ColumnKind::Integer,
            None => ColumnKind::Uuid,
        }
    }

    pub fn related(&self, slug: &str) -> Result<&'a SanitizedCollection> {
        let collection = self.config.collection(slug);
        collection.map(AsRef::as_ref).ok_or_else(|| {
            Error::configuration(
                "InvalidFieldRelationship",
                format!("A field has invalid relationship '{slug}'."),
            )
        })
    }

    pub fn track(&mut self, name: &str, table_use: TableUse) {
        let existing = self.uses.insert(name.into(), table_use);
        if matches!(
            (existing, table_use),
            (Some(TableUse::Field), TableUse::Companion)
                | (Some(TableUse::Companion), TableUse::Field)
        ) {
            self.clashes.insert(name.into());
        }
    }

    pub fn add_constraint(&mut self, table: &str, name: String, path: String) {
        let constraints = &mut self.schema.constraints;
        constraints
            .entry(table.into())
            .or_default()
            .insert(name, path);
    }

    pub fn number_block(&mut self, root: &str, key: usize, number: usize) {
        let numbers = &mut self.schema.block_numbers;
        numbers.insert((root.into(), key), number);
    }

    pub fn finish(&mut self, mut draft: Draft, has_locales: bool, id: &ColumnKind) {
        self.promote_long_foreign_keys(&mut draft.table);
        let name = draft.table.name.clone();
        self.schema.tables.insert(name.clone(), draft.table);
        if has_locales {
            let mut locales = Table {
                name: format!("{name}{}", self.options.locales_suffix),
                columns: draft.locale_columns,
                indexes: draft.locale_indexes,
                ..Table::default()
            };
            self.track(&locales.name, TableUse::Companion);
            self.schema
                .tables
                .insert(locales.name.clone(), Table::default());
            locales.columns.insert("id".into(), serial_id());
            locales.columns.insert(
                "_locale".into(),
                Column::required("_locale", ColumnKind::Locale),
            );
            locales.columns.insert(
                "_parentID".into(),
                Column::required("_parent_id", id.clone()),
            );
            locales.indexes.insert(
                "_localeParent".into(),
                Index::new(
                    self.free_index_name(&format!("{}_parent_id_locale_unique", locales.name), ""),
                    ["_parentID", "_locale"],
                )
                .unique(),
            );
            let key = self.foreign_key(&format!("{}_parent_id", locales.name), "_parentID", &name);
            locales.foreign_keys.insert("_parentIdFk".into(), key);
            self.promote_long_foreign_keys(&mut locales);
            self.schema.tables.insert(locales.name.clone(), locales);
        }
    }

    fn promote_long_foreign_keys(&self, table: &mut Table) {
        for (key, column) in &mut table.columns {
            let Some(reference) = &column.reference else {
                continue;
            };
            let name = format!("{}_{}_{}_id", table.name, column.name, reference.table);
            if !exceeds_limit(self.options.dialect, &format!("{name}_fk")) {
                continue;
            }
            if let Some(reference) = column.reference.take() {
                let foreign_key = ForeignKey {
                    name: fit(self.options.dialect, &name, "_fk"),
                    column: key.clone(),
                    reference,
                };
                table.foreign_keys.insert(format!("{key}Fk"), foreign_key);
            }
        }
    }

    fn root(&mut self, root_table: RootTable<'_>) -> Result<()> {
        let RootTable { name, fields, .. } = root_table;
        let mut draft = Draft {
            table: Table {
                name: name.clone(),
                ..Table::default()
            },
            locale_columns: IndexMap::new(),
            locale_indexes: IndexMap::new(),
        };
        if !root_table.filename_index.is_empty() {
            draft.table.indexes.insert(
                "filename_compound_index".into(),
                Index::new(
                    self.index_name(&format!("{name}_filename_compound")),
                    root_table.filename_index,
                )
                .unique(),
            );
        }
        let (id_column, id) = self.id_column(fields);
        draft.table.columns.insert("id".into(), id_column);
        let mut root = Root {
            name: &name,
            id: id.clone(),
            versions: root_table.versions,
            relationships: IndexSet::new(),
            unique_relationships: HashSet::new(),
            blocks: HashMap::new(),
        };
        let level = Level {
            index_table: name.clone(),
            parent_id: id.clone(),
            optional: root_table.drafts.is_some(),
            ..Level::default()
        };
        let lists = self.fields(&mut root, &mut draft, fields, &level)?;
        if root_table.timestamps {
            let columns = &mut draft.table.columns;
            columns.insert("createdAt".into(), now("created_at"));
            columns.insert("updatedAt".into(), now("updated_at"));
        }
        self.track(&name, TableUse::Root);
        self.finish(draft, lists.has_localized_field, &id);
        self.compound_indexes(&name, root_table.compound_indexes, root_table.versions)?;
        self.companions(root, &lists)
    }

    fn compound_indexes(
        &mut self,
        table: &str,
        indexes: &[SanitizedIndex],
        versions: bool,
    ) -> Result<()> {
        for index in indexes {
            let is_localized = index
                .fields
                .first()
                .is_some_and(|field| field.path_has_localized);
            let target = if is_localized {
                format!("{table}{}", self.options.locales_suffix)
            } else {
                table.into()
            };
            let mut on = Vec::with_capacity(index.fields.len());
            for field in &index.fields {
                if field.path_has_localized != is_localized {
                    return Err(Error::configuration(
                        "InvalidConfiguration",
                        format!(
                            "Compound indexes within localized and non localized fields are not supported in SQL. Expected {} to be {} localized.",
                            field.path,
                            if is_localized { "non" } else { "" }
                        ),
                    ));
                }
                let column = field.path.replace('.', "_");
                let table = self.schema.tables.get(&target);
                if !table.is_some_and(|table| table.columns.contains_key(&column)) {
                    return Err(Error::configuration(
                        "InvalidConfiguration",
                        format!(
                            "Column {column} for compound index on {} was not found in the {target} table.",
                            field.path
                        ),
                    ));
                }
                on.push(column);
            }
            if is_localized {
                on.push("_locale".into());
            }
            let joined = on.join("_");
            let name = self.index_name(if joined.len() > crate::name::MAX_LENGTH {
                "compound_index"
            } else {
                &joined
            });
            if let Some(table) = self.schema.tables.get_mut(&target) {
                let unique = index.unique && !versions;
                table.indexes.insert(
                    name.clone(),
                    Index {
                        name,
                        on,
                        unique,
                        ..Index::default()
                    },
                );
            }
        }
        Ok(())
    }

    fn list_table(
        &mut self,
        root: &Root<'_>,
        suffix: &str,
        value: (&str, ColumnKind),
        many: Many,
        is_localized: bool,
        order_suffix: &str,
    ) {
        let name = format!("{}{suffix}", root.name);
        self.track(&name, TableUse::Companion);
        self.schema.tables.insert(name.clone(), Table::default());
        let mut columns = IndexMap::from([("id".into(), serial_id())]);
        let (value_name, value_kind) = value;
        let value_column = Column::new(value_name, value_kind);
        let rest = [
            ("order", Column::required("order", ColumnKind::Integer)),
            ("parent", Column::required("parent_id", root.id.clone())),
            ("path", Column::required("path", ColumnKind::Varchar)),
        ];
        let is_first = value_name == "number";
        if is_first {
            columns.insert(value_name.into(), value_column.clone());
        }
        columns.extend(rest.map(|(key, column)| (key.into(), column)));
        if !is_first {
            columns.insert(value_name.into(), value_column);
        }
        let mut indexes = IndexMap::from([(
            "orderParentIdx".into(),
            Index::new(
                self.free_index_name(&format!("{name}_order_parent"), order_suffix),
                ["order", "parent"],
            ),
        )]);
        if many == Many::Indexed {
            let index = self.index_name(&format!("{name}_{value_name}"));
            indexes.insert(format!("{value_name}Idx"), Index::new(index, [value_name]));
        }
        if is_localized {
            columns.insert("locale".into(), Column::new("locale", ColumnKind::Locale));
            indexes.insert(
                "localeParent".into(),
                Index::new(
                    self.free_index_name(&format!("{name}_locale_parent"), ""),
                    ["locale", "parent"],
                ),
            );
        }
        let key = self.foreign_key(&format!("{name}_parent"), "parent", root.name);
        self.schema.tables.insert(
            name.clone(),
            Table {
                columns,
                foreign_keys: IndexMap::from([("parentFk".into(), key)]),
                indexes,
                ..Table::new(name)
            },
        );
    }

    fn companions(&mut self, root: Root<'_>, lists: &Lists) -> Result<()> {
        if lists.texts != Many::No {
            self.list_table(
                &root,
                "_texts",
                ("text", ColumnKind::Varchar),
                lists.texts,
                lists.has_localized_texts,
                "",
            );
        }
        if lists.numbers != Many::No {
            self.list_table(
                &root,
                "_numbers",
                ("number", ColumnKind::Numeric),
                lists.numbers,
                lists.has_localized_numbers,
                "_idx",
            );
        }
        if root.relationships.is_empty() {
            return Ok(());
        }
        let is_localized = lists.has_localized_relationships;
        let name = format!("{}{}", root.name, self.options.relations_suffix);
        let mut columns = IndexMap::from([
            ("id".into(), serial_id()),
            ("order".into(), Column::new("order", ColumnKind::Integer)),
            (
                "parent".into(),
                Column::required("parent_id", root.id.clone()),
            ),
            ("path".into(), Column::required("path", ColumnKind::Varchar)),
        ]);
        if is_localized {
            columns.insert("locale".into(), Column::new("locale", ColumnKind::Locale));
        }
        self.track(&name, TableUse::Companion);
        let mut indexes = IndexMap::new();
        for (key, column) in [
            ("order", "order"),
            ("parentIdx", "parent"),
            ("pathIdx", "path"),
        ] {
            let index = self.index_name(&format!("{name}_{column}"));
            indexes.insert(key.into(), Index::new(index, [column]));
        }
        if is_localized {
            let index = self.index_name(&format!("{name}_locale"));
            indexes.insert("localeIdx".into(), Index::new(index, ["locale"]));
        }
        let key = self.foreign_key(&format!("{name}_parent"), "parent", root.name);
        let mut foreign_keys = IndexMap::from([("parentFk".into(), key)]);
        for slug in &root.relationships {
            let collection = self.related(slug)?;
            let table = self.collection_table(collection)?;
            let column = format!("{slug}ID");
            columns.insert(
                column.clone(),
                Column::new(format!("{table}_id"), self.related_id(collection)),
            );
            let key = self.foreign_key(&format!("{name}_{}", snake_case(slug)), &column, &table);
            foreign_keys.insert(format!("{slug}IdFk"), key);
            let unique = root.unique_relationships.contains(slug);
            let mut on = vec![column];
            if unique {
                on.push("path".into());
            }
            if is_localized {
                on.push("locale".into());
            }
            let index = self.index_name(&format!("{name}_{table}_id"));
            indexes.insert(
                index.clone(),
                Index {
                    name: index,
                    on,
                    unique,
                    ..Index::default()
                },
            );
        }
        self.schema.tables.insert(
            name.clone(),
            Table {
                columns,
                foreign_keys,
                indexes,
                ..Table::new(name)
            },
        );
        Ok(())
    }

    fn name_row_id_indexes(&mut self) {
        let is_sqlite = self.options.dialect == Dialect::Sqlite;
        let key = |name: &str| match is_sqlite {
            true => name.to_ascii_lowercase(),
            false => name.into(),
        };
        let tables = &mut self.schema.tables;
        let names = self.indexes.iter().chain(tables.keys());
        let mut occupied: HashSet<String> = names.map(|name| key(name)).collect();
        for table in tables.values_mut() {
            if let Some(index) = table.indexes.get_mut("_parentUUIDIdx") {
                if occupied.contains(&key(&index.name)) {
                    index.name = numbered(
                        &format!("{}_parent_uuid", table.name),
                        "_idx",
                        |candidate| occupied.contains(&key(candidate)),
                    );
                }
                occupied.insert(key(&index.name));
            }
        }
    }
}
