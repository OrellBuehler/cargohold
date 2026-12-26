use std::sync::LazyLock;

use cargohold_contracts::{
    BlockRef, Document, Field, FieldAdmin, FieldComponents, SanitizedConfig, blocks, ui,
};
use indexmap::IndexMap;

use crate::filter::apply_base_filter;

type Texts = IndexMap<String, IndexMap<String, Document>>;

static TEXTS: LazyLock<Texts> = LazyLock::new(|| {
    serde_json::from_str(include_str!("texts.json")).expect("texts.json has the shape of Texts")
});

pub(crate) fn texts<'a>(language: &str, features: impl Iterator<Item = &'a str>) -> Document {
    let mut texts = Document::new();
    let Some(own) = TEXTS.get(language) else {
        return texts;
    };
    let mut found = Document::new();
    for key in features.chain(["general"]) {
        if let Some(texts) = own.get(key) {
            found.insert(key.into(), texts.clone().into());
        }
    }
    texts.insert("lexical".into(), found.into());
    texts
}

#[derive(Clone, Debug)]
pub(crate) enum SubFields {
    Named(String, Vec<Field>),
    Block { list: &'static str, block: BlockRef },
}

impl SubFields {
    pub fn names(&self) -> Vec<String> {
        let (list, slug) = match self {
            Self::Named(name, _) => return vec![name.clone()],
            Self::Block { list, block } => match block {
                BlockRef::Block(block) => (list, &block.slug),
                BlockRef::Slug(slug) => (list, slug),
            },
        };
        vec![format!("{list}.{slug}.fields"), format!("{list}.{slug}")]
    }

    pub fn load(&self, config: &SanitizedConfig) -> Vec<(String, Vec<Field>)> {
        let (list, block) = match self {
            Self::Named(name, fields) => return vec![(name.clone(), fields.clone())],
            Self::Block { list, block } => (list, block),
        };
        let block = match block {
            BlockRef::Block(block) => (**block).clone(),
            BlockRef::Slug(slug) => {
                let Some(block) = config.block(slug) else {
                    return Vec::new();
                };
                let mut block = block.block.clone();
                apply_base_filter(&mut block.fields);
                block
            }
        };
        let mut fields = block.fields.clone();
        let own = block.admin.as_ref().map(|admin| &admin.components);
        if let Some(own) = own.filter(|own| !own.is_empty()) {
            let mut components = FieldComponents::default();
            for (name, own_name) in [("Block", "Block"), ("BlockLabel", "Label")] {
                if let Some(component) = own.get(own_name) {
                    components.other.insert(name.into(), component.clone());
                }
            }
            let admin = FieldAdmin::new().components(components);
            fields.insert(0, ui("_components").admin(admin).into());
        }
        let field = blocks(format!("{list}_{}", block.slug)).block(block);
        let names = self.names().into_iter();
        names.zip([fields, vec![field.into()]]).collect()
    }
}
