use std::sync::Arc;

use cargohold_contracts::{
    AfterReadFields, Auth, Document, DocumentExt, Entity, EntityConfig, Error, FieldError, Id,
    ReadHookArgs, Req, Result, SanitizedCollection, User, Where, db::DbContext, field,
};
use cargohold_hooks::run_hooks;

pub(crate) type Collection = Arc<SanitizedCollection>;

pub(crate) const LOCAL_STRATEGY: &str = "local-jwt";

pub(crate) fn auth_of(collection: &SanitizedCollection) -> Result<&Auth> {
    collection
        .auth
        .get()
        .ok_or_else(|| Error::internal(format!("The collection {} has no login.", collection.slug)))
}

pub(crate) fn context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

pub(crate) fn id_of(user: &Document) -> Result<Id> {
    user.id()
        .ok_or_else(|| Error::internal("The user has no ID."))
}

pub(crate) fn by_id(id: &Id) -> Where {
    field("id").equals(id.clone())
}

pub(crate) fn without_trash(collection: &SanitizedCollection, filter: Where) -> Where {
    if collection.trash {
        filter.and(field("deletedAt").exists(false))
    } else {
        filter
    }
}

pub(crate) fn invalid<const N: usize>(
    req: &Req,
    collection: &SanitizedCollection,
    errors: [(&str, String); N],
) -> Error {
    let errors = errors.map(|(path, message)| FieldError {
        label: None,
        locale: None,
        message,
        path: path.into(),
        table_name: None,
    });
    let entity = Entity::Collection(&collection.slug);
    Error::validation(&req.i18n, Some(entity), None, errors.into())
}

pub(crate) fn mark(user: &mut Document, collection: &SanitizedCollection, strategy: &str) {
    user.insert("collection".into(), collection.slug.as_str().into());
    user.insert("_strategy".into(), strategy.into());
}

pub(crate) async fn with_read_access(
    req: &Req,
    collection: &Collection,
    user: Document,
    depth: Option<i64>,
    override_access: bool,
    show_hidden_fields: bool,
) -> Result<User> {
    let kept: Vec<_> = ["_sid", "_strategy", "collection"]
        .into_iter()
        .filter_map(|key| Some((key.to_owned(), user.get(key)?.clone())))
        .collect();
    let entity = EntityConfig::Collection(collection.clone());
    let args = AfterReadFields {
        depth: depth.unwrap_or(req.cms.config.default_depth),
        fallback_locale: req.fallback_locale.clone(),
        locale: req.locale.clone(),
        override_access,
        show_hidden_fields,
        ..AfterReadFields::new(entity, user)
    };
    let fields = &req.cms.operations.fields;
    let user = fields.after_read(req.clone(), args).await?;
    let mut user = run_hooks(&collection.hooks.after_read, user, |doc| ReadHookArgs {
        doc,
        query: None,
        find_many: false,
        collection: collection.clone(),
        override_access,
        req: req.clone(),
    })
    .await?;
    user.extend(kept);
    Ok(user.into())
}
