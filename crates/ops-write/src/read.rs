use cargohold_contracts::{
    AfterReadFields, Document, EntityConfig, ReadHookArgs, Req, Result, Where, field,
};
use cargohold_hooks::run_hooks;

use crate::Collection;

pub(crate) struct ReadOptions {
    pub depth: Option<i64>,
    pub override_access: bool,
    pub show_hidden_fields: bool,
}

pub(crate) async fn after_read(
    req: &Req,
    collection: &Collection,
    mut doc: Document,
    options: &ReadOptions,
) -> Result<Document> {
    if collection.auth.is_enabled() {
        doc.insert("collection".into(), collection.slug.as_str().into());
    }
    let args = AfterReadFields {
        depth: options.depth.unwrap_or(req.cms.config.default_depth),
        fallback_locale: req.fallback_locale.clone(),
        locale: req.locale.clone(),
        override_access: options.override_access,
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
