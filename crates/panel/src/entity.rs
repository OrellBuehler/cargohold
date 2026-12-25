use cargohold_contracts::{
    Document, EntityConfig, Error, Field, Req, Result, SanitizedCollection, SanitizedGlobal, Toggle,
};

use crate::schema::collection_fields;

pub(crate) fn find(
    req: &Req,
    collection: Option<&str>,
    global: Option<&str>,
) -> Result<EntityConfig> {
    match (collection, global) {
        (Some(slug), _) => Ok(EntityConfig::Collection(req.cms.collection(slug)?.clone())),
        (None, Some(slug)) => Ok(EntityConfig::Global(req.cms.global(slug)?.clone())),
        (None, None) => Err(Error::internal(
            "Neither a collection nor a global was named",
        )),
    }
}

pub(crate) fn collection(entity: &EntityConfig) -> Option<&SanitizedCollection> {
    match entity {
        EntityConfig::Collection(collection) => Some(collection),
        EntityConfig::Global(_) => None,
    }
}

pub(crate) fn global(entity: &EntityConfig) -> Option<&SanitizedGlobal> {
    match entity {
        EntityConfig::Collection(_) => None,
        EntityConfig::Global(global) => Some(global),
    }
}

pub(crate) fn has_drafts(entity: &EntityConfig) -> bool {
    match entity {
        EntityConfig::Collection(collection) => {
            matches!(&collection.versions, Toggle::Enabled(versions) if versions.drafts.is_enabled())
        }
        EntityConfig::Global(global) => {
            matches!(&global.versions, Toggle::Enabled(versions) if versions.drafts.is_enabled())
        }
    }
}

pub(crate) fn fields(req: &Req, entity: &EntityConfig) -> Vec<Field> {
    match entity {
        EntityConfig::Collection(collection) => collection_fields(req, collection),
        EntityConfig::Global(global) => global.fields.clone(),
    }
}

pub(crate) fn components(entity: &EntityConfig) -> &Document {
    match entity {
        EntityConfig::Collection(collection) => &collection.admin.components,
        EntityConfig::Global(global) => &global.admin.components,
    }
}
