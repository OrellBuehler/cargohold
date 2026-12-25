use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, Document, DocumentExt, EntityConfig, Error,
    FieldOperation, Req, Result, ValidateGlobal, ValidationResult, db, document, execute_access,
};
use cargohold_hooks::{
    ValidateDocument, ValidateLocales, Validated, validate_document, validate_locales,
};
use cargohold_ops_read::{DraftOf, document_from_version, find_draft};

use super::{Global, after_read, db_context, drafts, locale_of, read_fields};

pub(super) async fn validate_global(req: Req, args: ValidateGlobal) -> Result<ValidationResult> {
    let global = req.cms.global(&args.slug)?.clone();
    let ValidateGlobal {
        draft,
        override_access,
        ..
    } = args;
    let locales = ValidateLocales {
        entity: EntityConfig::Global(global.clone()),
        data: args.data,
        is_locale_keyed: false,
        locales: args.locales,
        operation: FieldOperation::Validate,
    };
    validate_locales(&req, locales, |req, data| {
        Box::pin(validate_locale(
            req,
            global.clone(),
            data,
            draft,
            override_access,
        ))
    })
    .await
}

async fn validate_locale(
    req: Req,
    global: Global,
    data: Option<Document>,
    draft: bool,
    override_access: bool,
) -> Result<Validated> {
    let mut access = Access::Allow;
    if !override_access {
        let rule = global.access.validate.as_ref();
        let args = AccessArgs {
            data: data.clone().map(Arc::new),
            ..AccessArgs::new(&req, &global.slug)
        };
        access = execute_access(rule.or(global.access.update.as_ref()), args, false).await?;
    }
    let stored = find_source(&req, &global, draft, &access).await?;
    let original_doc = AfterReadFields {
        draft,
        override_access: true,
        show_hidden_fields: true,
        ..read_fields(&req, &global, stored.clone())
    };
    let document = ValidateDocument {
        original_doc: Arc::new(after_read(&req, original_doc).await?),
        entity: EntityConfig::Global(global),
        id: None,
        data: data.unwrap_or_default(),
        doc_with_locales: Arc::new(stored),
        operation: FieldOperation::Validate,
        override_access,
        skip_hooks: false,
    };
    validate_document(&req, document).await
}

async fn find_source(req: &Req, global: &Global, draft: bool, access: &Access) -> Result<Document> {
    let query = db::FindGlobal {
        locale: locale_of(req),
        ..db::FindGlobal::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    let ctx = db_context(req);
    let main = db.find_global(&ctx, query.clone()).await?;
    let main = main.filter(|doc| !doc.is_empty());
    let refused = || Error::forbidden(&req.i18n);

    if draft && drafts(global).is_some() {
        let entity = EntityConfig::Global(global.clone());
        let base = main
            .clone()
            .unwrap_or_else(|| document! { "globalType": global.slug.as_str() });
        let newest = DraftOf {
            entity: &entity,
            doc: &base,
            access: &Access::Allow,
            version_id: None,
            select: None,
        };
        if let Some(version) = find_draft(req, newest).await? {
            if matches!(access, Access::Where(_)) {
                let id = version.id();
                let allowed = DraftOf {
                    access,
                    version_id: id.as_ref(),
                    ..newest
                };
                find_draft(req, allowed).await?.ok_or_else(refused)?;
            }
            return Ok(document_from_version(&base, version));
        }
    }

    let Some(main) = main else {
        return Ok(Document::new());
    };
    let Access::Where(filter) = access else {
        return Ok(main);
    };
    let allowed = db.find_global(&ctx, query.filter(filter.clone())).await?;
    allowed.filter(|doc| !doc.is_empty()).ok_or_else(refused)
}
