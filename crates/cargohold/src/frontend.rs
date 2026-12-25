use std::sync::Arc;

use cargohold_contracts::{Document, EntityConfig, Req, Result, UrlArgs};

async fn generate(req: &Req, entity: EntityConfig, doc: Document) -> Result<Option<String>> {
    let url = match &entity {
        EntityConfig::Collection(collection) => collection.frontend_url.clone(),
        EntityConfig::Global(global) => global.frontend_url.clone(),
    };
    let Some(url) = url else {
        return Ok(None);
    };
    let args = UrlArgs {
        req: req.clone(),
        data: Arc::new(doc),
        entity,
        frontend_url: None,
        token: None,
    };
    Ok(url.call(args).await?.filter(|url| !url.is_empty()))
}

pub async fn frontend_url(req: &Req, collection: &str, doc: Document) -> Result<Option<String>> {
    let entity = EntityConfig::Collection(req.cms.collection(collection)?.clone());
    generate(req, entity, doc).await
}

pub async fn global_frontend_url(req: &Req, global: &str, doc: Document) -> Result<Option<String>> {
    let entity = EntityConfig::Global(req.cms.global(global)?.clone());
    generate(req, entity, doc).await
}
