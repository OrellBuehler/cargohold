use std::sync::Arc;

use cargohold_auth::ensure_username_or_email;
use cargohold_contracts::{
    AfterReadFields, Document, Entity, EntityConfig, Error, FallbackLocale, FieldOperation, Id,
    Locale, Locales, Req, Result, Validate, ValidationResult, Where, db, field,
};
use cargohold_hooks::{
    ValidateDocument, ValidateLocales, Validated, flatten_locale, validate_document,
    validate_locales,
};
use cargohold_query::{append_version, exclude_trashed};
use cargohold_versions::has_drafts;
use http::StatusCode;

use crate::{Collection, access_filter, db_context, delete::locale, unique::check_unique};

#[derive(Clone, Default)]
pub(crate) struct Stored {
    pub doc_with_locales: Arc<Document>,
    pub original_doc: Arc<Document>,
    pub locale: Option<Locale>,
}

async fn load(
    req: &Req,
    collection: &Collection,
    args: &Validate,
    id: &Id,
    access: Option<Where>,
) -> Result<Document> {
    let missing = match access {
        Some(_) => Error::forbidden(&req.i18n),
        None => Error::not_found(&req.i18n),
    };
    let ctx = db_context(req);
    let own = exclude_trashed(collection, args.trash, field("id").equals(id.clone()));
    let filter = own.clone().and(access.clone().unwrap_or_default());
    if args.draft && has_drafts(collection) {
        let drafts = |filter| db::Find {
            locale: locale(req),
            filter: append_version(filter),
            ..db::Find::new(collection.slug.as_str())
                .limit(1)
                .pagination(false)
        };
        let found = req.cms.db.query_drafts(&ctx, drafts(filter.clone()));
        if let Some(doc) = found.await?.docs.into_iter().next() {
            return Ok(doc);
        }
        if access.is_some() {
            let found = req.cms.db.query_drafts(&ctx, drafts(own)).await?;
            if !found.docs.is_empty() {
                return Err(missing);
            }
        }
    }
    let find = db::FindOne {
        locale: locale(req),
        filter,
        ..db::FindOne::new(collection.slug.as_str())
    };
    req.cms.db.find_one(&ctx, find).await?.ok_or(missing)
}

async fn stored(req: &Req, collection: &Collection, args: &Validate) -> Result<Stored> {
    let mut access = None;
    if !args.override_access {
        let rules = &collection.access;
        let rule = rules.validate.as_ref().or(rules.update.as_ref());
        let data = args.data.as_ref();
        access = access_filter(req, collection, rule, args.id.as_ref(), data).await?;
    }
    let Some(id) = &args.id else {
        return match access {
            Some(_) => Err(Error::forbidden(&req.i18n)),
            None => Ok(Stored::default()),
        };
    };
    let doc = load(req, collection, args, id, access).await?;
    let read = AfterReadFields {
        draft: args.draft,
        fallback_locale: Some(FallbackLocale::Disabled),
        locale: req.locale.clone(),
        override_access: true,
        show_hidden_fields: true,
        ..AfterReadFields::new(EntityConfig::Collection(collection.clone()), doc.clone())
    };
    let fields = &req.cms.operations.fields;
    Ok(Stored {
        original_doc: Arc::new(fields.after_read(req.clone(), read).await?),
        doc_with_locales: Arc::new(doc),
        locale: req.locale.clone(),
    })
}

async fn validate_one(
    req: &Req,
    collection: &Collection,
    args: ValidateDocument,
) -> Result<Validated> {
    let id = args.id.clone();
    if !args.skip_hooks {
        let original = id.as_ref().map(|_| &*args.original_doc);
        if let Err(error) = ensure_username_or_email(req, collection, &args.data, original) {
            return Validated::new(&args.original_doc, &args.data).fail(req, error);
        }
    }
    let validated = validate_document(req, args).await?;
    if !validated.errors.is_empty() {
        return Ok(validated);
    }
    match check_unique(req, collection, id.as_ref(), &validated.data).await {
        Ok(()) => Ok(validated),
        Err(error) => validated.fail(req, error),
    }
}

pub(crate) async fn validate(
    req: Req,
    collection: Collection,
    mut args: Validate,
) -> Result<ValidationResult> {
    if args.id.is_none() && args.data.is_none() {
        return Err(Error::api(
            "Validation create simulation requires data.",
            StatusCode::BAD_REQUEST,
        ));
    }
    let entity = EntityConfig::Collection(collection.clone());
    let locales = ValidateLocales {
        entity: entity.clone(),
        data: args.data.take(),
        is_locale_keyed: false,
        locales: args.locales.take(),
        operation: FieldOperation::Validate,
    };
    validate_locales(&req, locales, |req, data| {
        let entity = entity.clone();
        let collection = collection.clone();
        let args = Validate {
            data,
            ..args.clone()
        };
        Box::pin(async move {
            let stored = stored(&req, &collection, &args).await?;
            let args = ValidateDocument {
                entity,
                id: args.id,
                data: args.data.unwrap_or_default(),
                original_doc: stored.original_doc,
                doc_with_locales: stored.doc_with_locales,
                operation: FieldOperation::Validate,
                override_access: args.override_access,
                skip_hooks: false,
            };
            validate_one(&req, &collection, args).await
        })
    })
    .await
}

pub(crate) async fn check_all_locales(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    data: &Document,
    stored: Stored,
    override_access: bool,
) -> Result<()> {
    let entity = EntityConfig::Collection(collection.clone());
    let operation = match id {
        Some(_) => FieldOperation::Update,
        None => FieldOperation::Create,
    };
    let locales = ValidateLocales {
        entity: entity.clone(),
        data: Some(data.clone()),
        is_locale_keyed: true,
        locales: Some(Locales(vec![Locale::All])),
        operation,
    };
    let result = validate_locales(req, locales, |req, data| {
        let entity = entity.clone();
        let collection = collection.clone();
        let id = id.cloned();
        let stored = stored.clone();
        Box::pin(async move {
            let original_doc = if req.locale == stored.locale {
                stored.original_doc
            } else {
                Arc::new(flatten_locale(&req, &entity, &stored.doc_with_locales))
            };
            let args = ValidateDocument {
                entity,
                id,
                data: data.unwrap_or_default(),
                original_doc,
                doc_with_locales: stored.doc_with_locales,
                operation,
                override_access,
                skip_hooks: true,
            };
            validate_one(&req, &collection, args).await
        })
    })
    .await?;
    if result.valid {
        return Ok(());
    }
    let entity = Entity::Collection(&collection.slug);
    Err(Error::validation(
        &req.i18n,
        Some(entity),
        id,
        result.errors,
    ))
}
