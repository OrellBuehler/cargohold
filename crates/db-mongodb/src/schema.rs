use std::{collections::HashMap, sync::Arc};

use cargohold_contracts::{
    Block, BlockRef, DefaultValue, Error, Field, FieldKind, FlattenedField, IdType, Relation,
    Result, SanitizedCollection, SanitizedConfig, SanitizedIndex, Toggle, Value, Virtual, json,
};
use cargohold_query::{collection_version_fields, global_version_fields, version_indexes};
use indexmap::IndexMap;
use mongodb::bson::{Bson, Document, doc};

use crate::names::{plural, stored_name};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdKind {
    BigInt,
    Number,
    ObjectId,
    Text,
}

impl IdKind {
    pub fn is_number(self) -> bool {
        matches!(self, Self::BigInt | Self::Number)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Level {
    pub nodes: IndexMap<String, Node>,
}

#[derive(Debug)]
pub(crate) struct Node {
    pub kind: Kind,
    pub is_list: bool,
    pub is_localized: bool,
    pub default: Option<Value>,
    index: Option<FieldIndex>,
}

#[derive(Debug)]
pub(crate) enum Kind {
    Bool,
    Date,
    Json,
    Number,
    Text { options: Vec<String> },
    Related(Related),
    Group(Arc<Level>),
    Rows(Arc<Level>),
    Blocks(IndexMap<String, Arc<Level>>),
    Point,
    Join,
}

#[derive(Debug)]
pub(crate) struct Related {
    pub is_polymorphic: bool,
    pub ids: HashMap<String, IdKind>,
}

#[derive(Clone, Copy, Debug)]
enum FieldIndex {
    Plain,
    Unique {
        is_sparse: bool,
    },
    Sphere {
        is_unique: bool,
        has_coordinates: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Index {
    pub keys: Document,
    pub name: Option<String>,
    pub is_unique: bool,
    pub is_sparse: bool,
    pub filter: Option<Document>,
}

impl Index {
    fn new(keys: Document) -> Self {
        Self {
            keys,
            name: None,
            is_unique: false,
            is_sparse: false,
            filter: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Collection,
    Global,
    Versions,
}

#[derive(Debug)]
pub(crate) struct Model {
    pub name: String,
    pub collection: String,
    pub slug: String,
    pub source: Source,
    pub fields: Vec<FlattenedField>,
    pub level: Level,
    pub id: IdKind,
    pub indexes: Vec<Index>,
}

#[derive(Debug)]
pub(crate) struct Models {
    pub collections: HashMap<String, Arc<Model>>,
    pub collection_versions: HashMap<String, Arc<Model>>,
    pub globals: HashMap<String, Arc<Model>>,
    pub global_versions: HashMap<String, Arc<Model>>,
    pub locales: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ModelOptions {
    pub pluralizes: bool,
    pub uses_big_int_ids: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Mode {
    disables_unique: bool,
    has_drafts: bool,
    indexes_sortable: bool,
}

struct Compiler<'a> {
    config: &'a SanitizedConfig,
    options: ModelOptions,
    blocks: HashMap<(String, Mode, bool), Arc<Level>>,
}

fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

fn unknown(what: &str, slug: &str) -> Error {
    Error::internal(format!(
        "ERROR: Failed to retrieve {what} with the slug \"{slug}\". Does not exist."
    ))
}

fn known<'a>(
    models: &'a HashMap<String, Arc<Model>>,
    what: &str,
    slug: &str,
) -> Result<&'a Arc<Model>> {
    models.get(slug).ok_or_else(|| unknown(what, slug))
}

impl Models {
    pub fn new(config: &SanitizedConfig, options: ModelOptions) -> Result<Self> {
        let mut compiler = Compiler {
            config,
            options,
            blocks: HashMap::new(),
        };
        let mut models = Self {
            collections: HashMap::new(),
            collection_versions: HashMap::new(),
            globals: HashMap::new(),
            global_versions: HashMap::new(),
            locales: compiler.locales(),
        };
        for collection in &config.collections {
            let slug = collection.slug.clone();
            let model = compiler.collection(collection)?;
            models.collections.insert(slug.clone(), Arc::new(model));
            if collection.versions.is_enabled() {
                let model = compiler.collection_versions(collection)?;
                models.collection_versions.insert(slug, Arc::new(model));
            }
        }
        for global in &config.globals {
            let slug = global.slug.clone();
            let mut level = compiler.level(&global.fields, Mode::default(), false, false);
            level.add_timestamps();
            let kind = Node {
                default: Some(slug.clone().into()),
                ..Node::plain(Kind::Text { options: vec![] })
            };
            level.nodes.shift_insert(2, "globalType".into(), kind);
            let model = Model {
                name: slug.clone(),
                collection: "globals".into(),
                slug: slug.clone(),
                source: Source::Global,
                fields: global.flattened_fields.clone(),
                id: IdKind::ObjectId,
                indexes: Vec::new(),
                level,
            };
            models.globals.insert(slug.clone(), Arc::new(model));
            if global.versions.is_enabled() {
                let name = stored_name(&slug, global.db_name.as_ref(), true);
                let fields = global_version_fields(config, global);
                let model = compiler.versions(&slug, name.clone(), name, fields, &[])?;
                models.global_versions.insert(slug, Arc::new(model));
            }
        }
        Ok(models)
    }

    pub fn collection(&self, slug: &str) -> Result<&Arc<Model>> {
        known(&self.collections, "collection", slug)
    }

    pub fn collection_versions(&self, slug: &str) -> Result<&Arc<Model>> {
        known(&self.collection_versions, "collection version model", slug)
    }

    pub fn global(&self, slug: &str) -> Result<&Arc<Model>> {
        known(&self.globals, "global", slug)
    }

    pub fn global_versions(&self, slug: &str) -> Result<&Arc<Model>> {
        known(&self.global_versions, "global version model", slug)
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<Model>> {
        self.collections
            .values()
            .chain(self.collection_versions.values())
            .chain(self.globals.values())
            .chain(self.global_versions.values())
    }
}

impl Level {
    fn add_timestamps(&mut self) {
        for name in ["updatedAt", "createdAt"] {
            let node = self.nodes.shift_remove(name);
            let node = node.unwrap_or_else(|| Node::plain(Kind::Date));
            self.nodes.shift_insert(0, name.into(), node);
        }
    }
}

impl Level {
    pub fn find(&self, path: &str, locales: &[String]) -> Option<&Node> {
        let mut segments = path.split('.').peekable();
        let mut level = self;
        loop {
            let node = level.nodes.get(segments.next()?)?;
            if node.is_localized {
                let locale = segments.next()?;
                locales.iter().find(|known| *known == locale)?;
            }
            let is_list = node.is_list || matches!(node.kind, Kind::Rows(_));
            if is_list {
                segments.next_if(|segment| segment.parse::<usize>().is_ok());
            }
            if segments.peek().is_none() {
                return Some(node);
            }
            level = match &node.kind {
                Kind::Group(level) | Kind::Rows(level) => level,
                _ => return None,
            };
        }
    }
}

impl Node {
    fn plain(kind: Kind) -> Self {
        Self {
            kind,
            is_list: false,
            is_localized: false,
            default: None,
            index: None,
        }
    }
}

fn is_virtual(field: &Field) -> bool {
    match &field.virtual_field {
        None | Some(Virtual::Unstored(false)) => false,
        Some(Virtual::Unstored(true)) => true,
        Some(Virtual::Path(path)) => !path.is_empty(),
    }
}

fn static_default(field: &Field) -> Option<Value> {
    match &field.default_value {
        Some(DefaultValue::Value(value)) => Some(value.clone()),
        Some(DefaultValue::Function(_)) | None => None,
    }
}

impl Compiler<'_> {
    fn locales(&self) -> Vec<String> {
        let localization = self.config.localization.iter();
        localization
            .flat_map(|localization| &localization.locales)
            .map(|locale| locale.code.clone())
            .collect()
    }

    fn id_kind(&self, kind: Option<IdType>) -> IdKind {
        match kind {
            None => IdKind::ObjectId,
            Some(IdType::Text) => IdKind::Text,
            Some(IdType::Number) if self.options.uses_big_int_ids => IdKind::BigInt,
            Some(IdType::Number) => IdKind::Number,
        }
    }

    fn collection(&mut self, collection: &SanitizedCollection) -> Result<Model> {
        let mode = Mode {
            disables_unique: false,
            has_drafts: has_drafts(collection),
            indexes_sortable: self.config.index_sortable_fields,
        };
        let mut level = self.level(&collection.fields, mode, false, false);
        let mut fields = collection.fields.iter();
        if fields.any(|field| field.name.as_deref() == Some("id")) {
            level.nodes.shift_remove("id");
        }
        if collection.timestamps {
            level.add_timestamps();
        }
        let mut indexes = self.indexes(&level, &collection.sanitized_indexes, mode);
        if let Toggle::Enabled(upload) = &collection.upload
            && !upload.filename_compound_index.is_empty()
        {
            let paths = upload.filename_compound_index.iter();
            indexes.push(Index {
                is_unique: true,
                ..Index::new(paths.map(|path| (path.clone(), Bson::Int32(1))).collect())
            });
        }
        let name = stored_name(&collection.slug, collection.db_name.as_ref(), false);
        Ok(Model {
            collection: self.collection_name(&name, collection),
            name,
            slug: collection.slug.clone(),
            source: Source::Collection,
            fields: collection.flattened_fields.clone(),
            id: self.id_kind(collection.custom_id_type),
            indexes,
            level,
        })
    }

    fn collection_name(&self, name: &str, collection: &SanitizedCollection) -> String {
        if self.options.pluralizes && collection.db_name.is_none() {
            plural(name)
        } else {
            name.into()
        }
    }

    fn collection_versions(&mut self, collection: &SanitizedCollection) -> Result<Model> {
        let name = stored_name(&collection.slug, collection.db_name.as_ref(), true);
        let stored = self.collection_name(&name, collection);
        let fields = collection_version_fields(self.config, collection);
        let indexes = version_indexes(&collection.sanitized_indexes);
        self.versions(&collection.slug, name, stored, fields, &indexes)
    }

    fn versions(
        &mut self,
        slug: &str,
        name: String,
        collection: String,
        fields: Vec<FlattenedField>,
        indexes: &[SanitizedIndex],
    ) -> Result<Model> {
        let mode = Mode {
            disables_unique: true,
            has_drafts: true,
            indexes_sortable: self.config.index_sortable_fields,
        };
        let own: Vec<Field> = fields.iter().map(|field| field.field.clone()).collect();
        let level = self.level(&own, mode, false, false);
        Ok(Model {
            name,
            collection,
            slug: slug.into(),
            source: Source::Versions,
            fields,
            id: IdKind::ObjectId,
            indexes: self.indexes(&level, indexes, mode),
            level,
        })
    }

    fn level(
        &mut self,
        fields: &[Field],
        mode: Mode,
        parent_is_localized: bool,
        is_block: bool,
    ) -> Level {
        let mut level = Level::default();
        self.fields(fields, mode, parent_is_localized, &mut level);
        if is_block {
            let node = || Node::plain(Kind::Text { options: vec![] });
            level.nodes.entry("blockType".into()).or_insert_with(node);
        }
        level
    }

    fn fields(
        &mut self,
        fields: &[Field],
        mode: Mode,
        parent_is_localized: bool,
        level: &mut Level,
    ) {
        for field in fields {
            if is_virtual(field) {
                continue;
            }
            match (&field.kind, field.name()) {
                (FieldKind::Row(_) | FieldKind::Collapsible(_) | FieldKind::Tabs(_), _) => {
                    self.fields(field.fields(), mode, parent_is_localized, level);
                }
                (FieldKind::Group(_) | FieldKind::Tab(_), None) => {
                    let is_localized = parent_is_localized || field.localized;
                    self.fields(field.fields(), mode, is_localized, level);
                }
                (_, Some(name)) => {
                    if let Some(node) = self.node(field, mode, parent_is_localized) {
                        level.nodes.insert(name.into(), node);
                    }
                }
                _ => {}
            }
        }
    }

    fn node(&mut self, field: &Field, mode: Mode, parent_is_localized: bool) -> Option<Node> {
        let is_localized =
            field.localized && !parent_is_localized && self.config.localization.is_some();
        let within_localized = parent_is_localized || field.localized;
        let nested = Mode {
            indexes_sortable: false,
            ..mode
        };
        let options = |options: &[cargohold_contracts::SelectOption]| {
            options.iter().map(|option| option.value().into()).collect()
        };
        let mut default = static_default(field);
        let kind = match &field.kind {
            FieldKind::Checkbox(_) => Kind::Bool,
            FieldKind::Date(_) => Kind::Date,
            FieldKind::Json(_) | FieldKind::RichText(_) => Kind::Json,
            FieldKind::Number(_) => Kind::Number,
            FieldKind::Code(_)
            | FieldKind::Email(_)
            | FieldKind::Slug(_)
            | FieldKind::Text(_)
            | FieldKind::Textarea(_) => Kind::Text { options: vec![] },
            FieldKind::Radio(radio) => Kind::Text {
                options: options(&radio.options),
            },
            FieldKind::Select(select) => {
                if select.has_many {
                    default = Some(json!([]));
                }
                Kind::Text {
                    options: options(&select.options),
                }
            }
            FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                Kind::Related(self.related(field.relation_to()?))
            }
            FieldKind::Group(_) => {
                let mode = Mode {
                    indexes_sortable: mode.indexes_sortable
                        && mode.has_drafts
                        && field.name() == Some("version"),
                    ..mode
                };
                let level = self.level(field.fields(), mode, within_localized, false);
                Kind::Group(Arc::new(level))
            }
            FieldKind::Tab(_) => {
                default = None;
                let level = self.level(field.fields(), nested, within_localized, false);
                Kind::Group(Arc::new(level))
            }
            FieldKind::Array(_) => {
                let level = self.level(field.fields(), nested, within_localized, false);
                Kind::Rows(Arc::new(level))
            }
            FieldKind::Blocks(blocks) => {
                let mut levels = IndexMap::new();
                for block in &blocks.blocks {
                    if let Some((slug, level)) = self.block(block, mode, within_localized) {
                        levels.insert(slug, level);
                    }
                }
                Kind::Blocks(levels)
            }
            FieldKind::Point(_) => {
                default = default.map(|value| json!({ "type": "Point", "coordinates": value }));
                Kind::Point
            }
            FieldKind::Join(_) => Kind::Join,
            FieldKind::Collapsible(_)
            | FieldKind::Row(_)
            | FieldKind::Tabs(_)
            | FieldKind::Ui(_) => return None,
        };
        let is_unique = field.unique && !mode.disables_unique;
        let index = match &kind {
            Kind::Point => Some(FieldIndex::Sphere {
                is_unique,
                has_coordinates: field.unique && mode.disables_unique && is_localized,
            }),
            Kind::Rows(_) | Kind::Blocks(_) | Kind::Join => None,
            Kind::Group(_) if matches!(field.kind, FieldKind::Tab(_)) => None,
            _ if is_unique => Some(FieldIndex::Unique {
                is_sparse: is_localized
                    || mode.has_drafts
                    || (!matches!(kind, Kind::Group(_)) && !field.required),
            }),
            _ => (field.index || mode.indexes_sortable).then_some(FieldIndex::Plain),
        };
        Some(Node {
            kind,
            is_list: field.has_many(),
            is_localized,
            default,
            index,
        })
    }

    fn related(&self, relation: &Relation) -> Related {
        let ids = relation.collections().iter().filter_map(|slug| {
            let collection = self.config.collection(slug)?;
            Some((slug.clone(), self.id_kind(collection.custom_id_type)))
        });
        Related {
            is_polymorphic: relation.is_polymorphic(),
            ids: ids.collect(),
        }
    }

    fn block(
        &mut self,
        block: &BlockRef,
        mode: Mode,
        is_localized: bool,
    ) -> Option<(String, Arc<Level>)> {
        let slug = match block {
            BlockRef::Slug(slug) => slug,
            BlockRef::Block(block) => {
                let level = self.level(&block.fields, mode, is_localized, true);
                return Some((block.slug.clone(), Arc::new(level)));
            }
        };
        let key = (slug.clone(), mode, is_localized);
        if let Some(level) = self.blocks.get(&key) {
            return Some((slug.clone(), level.clone()));
        }
        let config = self.config;
        let block: &Block = config.block(slug)?;
        let level = Arc::new(self.level(&block.fields, mode, is_localized, true));
        self.blocks.insert(key, level.clone());
        Some((slug.clone(), level))
    }

    fn indexes(&self, level: &Level, compound: &[SanitizedIndex], mode: Mode) -> Vec<Index> {
        let locales = self.locales();
        let mut indexes = Vec::new();
        field_indexes(level, "", &locales, &mut indexes);
        for index in compound {
            compound_index(index, mode, &locales, &mut indexes);
        }
        let mut distinct: Vec<Index> = Vec::with_capacity(indexes.len());
        for index in indexes {
            if !distinct.contains(&index) {
                distinct.push(index);
            }
        }
        distinct
    }
}

fn field_indexes(level: &Level, prefix: &str, locales: &[String], indexes: &mut Vec<Index>) {
    for (name, node) in &level.nodes {
        let path = format!("{prefix}{name}");
        if !node.is_localized {
            node_indexes(node, &path, locales, indexes);
            continue;
        }
        for locale in locales {
            node_indexes(node, &format!("{path}.{locale}"), locales, indexes);
        }
    }
}

fn node_indexes(node: &Node, path: &str, locales: &[String], indexes: &mut Vec<Index>) {
    let nested = format!("{path}.");
    match &node.kind {
        Kind::Group(level) | Kind::Rows(level) => field_indexes(level, &nested, locales, indexes),
        Kind::Blocks(blocks) => {
            for level in blocks.values() {
                field_indexes(level, &nested, locales, indexes);
            }
        }
        _ => {}
    }
    let index = match node.index {
        None => return,
        Some(FieldIndex::Plain) => Index::new(doc! { path: 1 }),
        Some(FieldIndex::Unique { is_sparse }) => Index {
            is_unique: true,
            is_sparse,
            ..Index::new(doc! { path: 1 })
        },
        Some(FieldIndex::Sphere {
            is_unique,
            has_coordinates,
        }) => {
            if has_coordinates {
                indexes.push(Index {
                    is_sparse: true,
                    ..Index::new(doc! { format!("{path}.coordinates"): 1 })
                });
            }
            Index {
                is_unique,
                is_sparse: is_unique,
                ..Index::new(doc! { path: "2dsphere" })
            }
        }
    };
    indexes.push(index);
}

fn compound_index(
    index: &SanitizedIndex,
    mode: Mode,
    locales: &[String],
    indexes: &mut Vec<Index>,
) {
    let is_unique = index.unique && !mode.disables_unique;
    let is_partial = !index.require_exists.is_empty();
    let is_field_localized = index.fields.iter().any(|field| field.path_has_localized);
    let is_filter_localized = index
        .require_exists
        .iter()
        .any(|required| required.path_has_localized);
    let per_locale = is_partial && (is_field_localized || is_filter_localized);
    let variants: Vec<Option<&String>> = if per_locale && !locales.is_empty() {
        locales.iter().map(Some).collect()
    } else {
        vec![None]
    };
    let localized = |path: &str, locale: &str| path.replace("<locale>", locale);
    for locale in variants {
        let mut keys = Document::new();
        for field in &index.fields {
            match locale {
                _ if !field.path_has_localized => {
                    keys.insert(&field.path, 1);
                }
                Some(locale) => {
                    keys.insert(localized(&field.localized_path, locale), 1);
                }
                None if is_partial || locales.is_empty() => {
                    keys.insert(&field.path, 1);
                }
                None => {
                    for locale in locales {
                        keys.insert(localized(&field.localized_path, locale), 1);
                    }
                }
            }
        }
        let filter = is_partial.then(|| {
            let required = index.require_exists.iter().map(|required| {
                let path = match locale.filter(|_| required.path_has_localized) {
                    Some(locale) => localized(&required.localized_path, locale),
                    None => required.path.clone(),
                };
                (path, Bson::Document(doc! { "$exists": true }))
            });
            required.collect()
        });
        let name = locale
            .filter(|_| !is_field_localized)
            .map(|locale| format!("{}_{locale}_require_exists", key_names(&keys)));
        indexes.push(Index {
            name,
            is_unique,
            filter,
            ..Index::new(keys)
        });
    }
}

fn key_names(keys: &Document) -> String {
    let names: Vec<_> = keys.keys().map(String::as_str).collect();
    names.join("_")
}
