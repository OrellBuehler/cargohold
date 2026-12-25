use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

use indexmap::IndexMap;
use serde::{Serialize, Serializer};

use crate::{
    Authorship, Block, BlockRef, Collection, Endpoint, Field, FieldKind, Global, IdType, Locale,
    Settings, Toggle,
};

#[derive(Clone, Debug, Serialize)]
pub struct SanitizedConfig {
    #[serde(flatten)]
    pub settings: Settings,
    pub collections: Vec<Arc<SanitizedCollection>>,
    pub globals: Vec<Arc<SanitizedGlobal>>,
    pub blocks: Vec<Arc<FlattenedBlock>>,
}

impl SanitizedConfig {
    pub fn collection(&self, slug: &str) -> Option<&Arc<SanitizedCollection>> {
        self.collections
            .iter()
            .find(|collection| collection.slug == slug)
    }

    pub fn global(&self, slug: &str) -> Option<&Arc<SanitizedGlobal>> {
        self.globals.iter().find(|global| global.slug == slug)
    }

    pub fn block(&self, slug: &str) -> Option<&Arc<FlattenedBlock>> {
        self.blocks.iter().find(|block| block.slug == slug)
    }
}

impl Deref for SanitizedConfig {
    type Target = Settings;

    fn deref(&self) -> &Settings {
        &self.settings
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizedCollection {
    #[serde(flatten)]
    pub config: Collection,
    pub flattened_fields: Vec<FlattenedField>,
    pub joins: IndexMap<String, Vec<SanitizedJoin>>,
    pub polymorphic_joins: Vec<SanitizedJoin>,
    pub sanitized_indexes: Vec<SanitizedIndex>,
    #[serde(rename = "customIDType", skip_serializing_if = "Option::is_none")]
    pub custom_id_type: Option<IdType>,
}

impl From<Collection> for SanitizedCollection {
    fn from(config: Collection) -> Self {
        Self {
            flattened_fields: flatten_fields(&config.fields),
            config,
            joins: IndexMap::new(),
            polymorphic_joins: Vec::new(),
            sanitized_indexes: Vec::new(),
            custom_id_type: None,
        }
    }
}

impl Deref for SanitizedCollection {
    type Target = Collection;

    fn deref(&self) -> &Collection {
        &self.config
    }
}

impl DerefMut for SanitizedCollection {
    fn deref_mut(&mut self) -> &mut Collection {
        &mut self.config
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizedGlobal {
    #[serde(flatten)]
    pub config: Global,
    pub flattened_fields: Vec<FlattenedField>,
}

impl From<Global> for SanitizedGlobal {
    fn from(config: Global) -> Self {
        Self {
            flattened_fields: flatten_fields(&config.fields),
            config,
        }
    }
}

impl Deref for SanitizedGlobal {
    type Target = Global;

    fn deref(&self) -> &Global {
        &self.config
    }
}

impl DerefMut for SanitizedGlobal {
    fn deref_mut(&mut self) -> &mut Global {
        &mut self.config
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlattenedField {
    #[serde(flatten)]
    pub field: Field,
    #[serde(rename = "flattenedFields", skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Self>,
    #[serde(rename = "flattenedBlocks", skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<FlattenedBlockRef>,
    #[serde(rename = "targetField", skip_serializing_if = "Option::is_none")]
    pub target: Option<Field>,
}

impl FlattenedField {
    pub fn new(field: impl Into<Field>) -> Self {
        Self {
            field: field.into(),
            fields: Vec::new(),
            blocks: Vec::new(),
            target: None,
        }
    }
}

impl Deref for FlattenedField {
    type Target = Field;

    fn deref(&self) -> &Field {
        &self.field
    }
}

pub fn flatten_fields(fields: &[Field]) -> Vec<FlattenedField> {
    let mut flattened = Vec::new();
    for field in fields {
        let nested = field.fields();
        match &field.kind {
            FieldKind::Ui(_) => {}
            FieldKind::Row(_) | FieldKind::Collapsible(_) => {
                flattened.extend(flatten_fields(nested));
            }
            FieldKind::Group(_) | FieldKind::Tab(_) if field.name().is_none() => {
                flattened.extend(flatten_fields(nested));
            }
            FieldKind::Tabs(tabs) => flattened.extend(flatten_fields(&tabs.tabs)),
            FieldKind::Blocks(blocks) => flattened.push(FlattenedField {
                blocks: blocks.blocks.iter().map(FlattenedBlockRef::from).collect(),
                ..FlattenedField::new(field.clone())
            }),
            _ => flattened.push(FlattenedField {
                fields: flatten_fields(nested),
                ..FlattenedField::new(field.clone())
            }),
        }
    }
    flattened
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum FlattenedBlockRef {
    Slug(String),
    Block(Arc<FlattenedBlock>),
}

impl From<&BlockRef> for FlattenedBlockRef {
    fn from(block: &BlockRef) -> Self {
        match block {
            BlockRef::Slug(slug) => Self::Slug(slug.clone()),
            BlockRef::Block(block) => {
                Self::Block(Arc::new(FlattenedBlock::from(Block::clone(block))))
            }
        }
    }
}

impl FlattenedBlockRef {
    pub fn slug(&self) -> &str {
        match self {
            Self::Slug(slug) => slug,
            Self::Block(block) => &block.slug,
        }
    }

    pub fn resolve<'a>(&'a self, config: &'a SanitizedConfig) -> Option<&'a Arc<FlattenedBlock>> {
        match self {
            Self::Slug(slug) => config.block(slug),
            Self::Block(block) => Some(block),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlattenedBlock {
    #[serde(flatten)]
    pub block: Block,
    pub flattened_fields: Vec<FlattenedField>,
}

impl From<Block> for FlattenedBlock {
    fn from(block: Block) -> Self {
        Self {
            flattened_fields: flatten_fields(&block.fields),
            block,
        }
    }
}

impl Deref for FlattenedBlock {
    type Target = Block;

    fn deref(&self) -> &Block {
        &self.block
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizedJoin {
    pub field: Field,
    pub join_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub localized_path: Option<String>,
    pub parent_is_localized: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_field: Option<Field>,
}

impl SanitizedJoin {
    pub fn foreign_path(&self, locale: Option<&Locale>) -> Option<String> {
        let locale = locale.map_or("undefined", Locale::as_str);
        self.localized_path
            .as_ref()
            .map(|path| path.replacen("<locale>", locale, 1))
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizedIndex {
    pub fields: Vec<IndexedField>,
    pub unique: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub require_exists: Vec<RequiredPath>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequiredPath {
    pub localized_path: String,
    pub path: String,
    pub path_has_localized: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedField {
    pub field: FlattenedField,
    pub localized_path: String,
    pub path: String,
    pub path_has_localized: bool,
}

#[derive(Clone, Debug)]
pub enum EntityConfig {
    Collection(Arc<SanitizedCollection>),
    Global(Arc<SanitizedGlobal>),
}

macro_rules! entity {
    ($($name:ident: $output:ty;)+) => {
        impl EntityConfig {
            $(pub fn $name(&self) -> &$output {
                match self {
                    Self::Collection(collection) => &collection.$name,
                    Self::Global(global) => &global.$name,
                }
            })+
        }
    };
}

entity! {
    slug: str;
    fields: [Field];
    flattened_fields: [FlattenedField];
    authorship: Toggle<Authorship>;
    endpoints: Toggle<Vec<Endpoint>>;
}

impl Serialize for EntityConfig {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Collection(collection) => collection.serialize(serializer),
            Self::Global(global) => global.serialize(serializer),
        }
    }
}
