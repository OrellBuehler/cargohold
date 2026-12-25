use std::sync::Arc;

use cargohold_contracts::{
    AfterReadFields, Document, EntityConfig, ReadHookArgs, Req, Result, Select, Where, field,
};
use cargohold_hooks::run_hooks;

use crate::Collection;

#[derive(Default)]
pub(crate) struct ReadOptions {
    pub depth: Option<i64>,
    pub draft: bool,
    pub override_access: bool,
    pub select: Option<Arc<Select>>,
    pub show_hidden_fields: bool,
}

pub(crate) fn with_collection(collection: &Collection, mut doc: Document) -> Document {
    if collection.auth.is_enabled() {
        doc.insert("collection".into(), collection.slug.as_str().into());
    }
    doc
}

pub(crate) async fn after_read(
    req: &Req,
    collection: &Collection,
    doc: Document,
    options: &ReadOptions,
) -> Result<Document> {
    let args = AfterReadFields {
        depth: options.depth.unwrap_or(req.cms.config.default_depth),
        draft: options.draft,
        fallback_locale: req.fallback_locale.clone(),
        locale: req.locale.clone(),
        override_access: options.override_access,
        select: options.select.clone(),
        show_hidden_fields: options.show_hidden_fields,
        ..AfterReadFields::new(EntityConfig::Collection(collection.clone()), doc)
    };
    let fields = &req.cms.operations.fields;
    let doc = fields.after_read(req.clone(), args).await?;
    run_hooks(&collection.hooks.after_read, doc, |doc| ReadHookArgs {
        doc,
        query: None,
        find_many: false,
        collection: collection.clone(),
        override_access: options.override_access,
        req: req.clone(),
    })
    .await
}

pub(crate) fn without_trash(collection: &Collection, trash: bool, filter: Where) -> Where {
    if collection.trash && !trash {
        filter.and(field("deletedAt").exists(false))
    } else {
        filter
    }
}
