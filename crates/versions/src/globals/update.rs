use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, AfterChangeFields, AfterReadFields, BeforeChangeFields,
    BeforeValidateFields, Document, DocumentExt, Entity, EntityConfig, Error, FieldOperation,
    GlobalAfterChangeArgs, GlobalBeforeValidateArgs, HookOperation, Locale, Operation, Req, Result,
    Select, UpdateGlobal, Where, db, execute_access, now_iso,
};
use cargohold_hooks::{
    ValidateDocument, ValidateLocales, before_global_operation, flatten_locale, run_hooks,
    validate_document, validate_locales,
};

use crate::status::{
    LocalizedStatus, StatusIntent, StatusRequest, has_status_by_locale, published_in_locale,
    with_status_of,
};

use super::{
    Global, after_read, db_context, drafts, drop_unselected_type, locale_of,
    locks::take_lock,
    read_fields, read_hook_args, select_for,
    versions::{Latest, Save, latest, read_stored, save},
};

fn status_request(args: &UpdateGlobal) -> Result<StatusRequest> {
    let request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    request.check()?;
    Ok(request)
}

fn requested_status(req: &Req, global: &Global, request: StatusRequest) -> Option<&'static str> {
    request.status(req, drafts(global), req.locale.as_ref())
}

fn has_status(data: &Document, status: Option<&str>) -> bool {
    status.is_some() && data.text("_status") == status
}

async fn store(
    req: &Req,
    global: &Global,
    is_stored: bool,
    mut doc: Document,
    select: Option<&Select>,
) -> Result<Document> {
    let now = now_iso();
    if !doc.text("createdAt").is_some_and(|time| !time.is_empty()) {
        doc.insert("createdAt".into(), now.as_str().into());
    }
    doc.insert("updatedAt".into(), now.as_str().into());
    let ctx = db_context(req);
    let mut doc = if is_stored {
        let update = db::UpdateGlobal {
            select: select.cloned(),
            ..db::UpdateGlobal::new(global.slug.as_str(), doc)
        };
        req.cms.db.update_global(&ctx, update).await?
    } else {
        let create = db::CreateGlobal::new(global.slug.as_str(), doc);
        req.cms.db.create_global(&ctx, create).await?
    };
    doc.insert("updatedAt".into(), now.into());
    Ok(doc)
}

pub(super) async fn update_global(req: Req, mut args: UpdateGlobal) -> Result<Document> {
    let global = req.cms.global(&args.slug)?.clone();
    let entity = EntityConfig::Global(global.clone());
    let request = status_request(&args)?;
    let intent = StatusIntent::set(&mut args.data, requested_status(&req, &global, request));
    let override_access = args.override_access;
    let args = before_global_operation(&req, &global, HookOperation::Update, override_access, args)
        .await?;
    let request = status_request(&args)?;
    let UpdateGlobal {
        mut data,
        override_access,
        override_lock,
        ..
    } = args;
    let requested = requested_status(&req, &global, request);
    let status = StatusIntent::reconcile(intent, &mut data, requested);
    let is_for_all = status == requested;
    let publishes_all = is_for_all && request.publishes_all(drafts(&global), req.locale.as_ref());
    let unpublishes_all = is_for_all && request.unpublish_all;

    let has_drafts = drafts(&global).is_some();
    let is_draft = args.draft && has_drafts && !has_status(&data, Some("published"));
    if is_draft {
        data.insert("_status".into(), "draft".into());
    }
    let submitted = unpublishes_all.then(|| {
        data.keys()
            .map(|key| key.split('.').next().unwrap_or(key).into())
            .collect()
    });

    let mut access = Access::Allow;
    if !override_access {
        let access_args = AccessArgs {
            data: Some(Arc::new(data.clone())),
            ..AccessArgs::new(&req, &global.slug)
        };
        access = execute_access(global.access.update.as_ref(), access_args, false).await?;
    }
    let locale = match publishes_all || unpublishes_all {
        true => Some(Locale::All.as_str().into()),
        false => locale_of(&req),
    };
    let stored = latest(&req, &global, locale, &access).await?;
    check_access(&req, &access, &stored, is_draft)?;

    let with_locales = Arc::new(stored.doc);
    let original_doc = AfterReadFields {
        draft: args.draft,
        override_access: true,
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, Document::clone(&with_locales))
    };
    let original_doc = Arc::new(after_read(&req, original_doc).await?);
    take_lock(&req, &global, override_lock).await?;

    let all_statuses = with_status_of(&original_doc, &with_locales).map(Arc::new);
    let doc_for_hooks = |data: &Document, is_allowed: bool| {
        let is_changed = is_allowed && has_status(data, status);
        all_statuses.clone().filter(|_| is_changed)
    };
    let fields = &req.cms.operations.fields;
    let before_validate = BeforeValidateFields {
        doc_for_hooks: doc_for_hooks(&data, true),
        entity: entity.clone(),
        id: None,
        data,
        doc: Some(original_doc.clone()),
        draft: is_draft,
        operation: FieldOperation::Update,
        override_access,
    };
    let validated = fields.before_validate(req.clone(), before_validate).await?;
    let data = validated.data;
    let is_allowed = !validated.denied.iter().any(|path| path == "_status");
    let hook_doc = doc_for_hooks(&data, is_allowed).unwrap_or_else(|| original_doc.clone());
    let hook_args = |data| GlobalBeforeValidateArgs {
        data,
        original_doc: Some(hook_doc.clone()),
        operation: Operation::Update,
        global: global.clone(),
        draft: is_draft,
        override_access,
        override_lock,
        req: req.clone(),
    };
    let data = run_hooks(&global.hooks.before_validate, data, hook_args).await?;
    let data = run_hooks(&global.hooks.before_change, data, hook_args).await?;

    let change = BeforeChangeFields {
        entity: entity.clone(),
        id: None,
        data: data.clone(),
        doc: hook_doc.clone(),
        doc_with_locales: with_locales.clone(),
        draft: is_draft,
        fields_to_validate: submitted,
        is_validation: false,
        operation: FieldOperation::Update,
        override_access: false,
        skip_hooks: false,
        skip_validation: is_draft && !drafts(&global).is_some_and(|drafts| drafts.validate),
    };
    let changed = fields.before_change(req.clone(), change).await?;
    let given = changed.data_for_locale();
    let applies_to_all = is_allowed && has_status(&data, status) && has_status(given, status);
    let is_given = given.contains_key("_status");
    let mut doc = changed.data;
    if status.is_some()
        && !applies_to_all
        && !is_given
        && let Some(statuses) = with_locales
            .get("_status")
            .filter(|status| status.is_object())
    {
        doc.insert("_status".into(), statuses.clone());
    }
    let is_localized = has_status_by_locale(&req, drafts(&global));
    if is_localized {
        let resolved = LocalizedStatus {
            req: &req,
            fields: &global.fields,
            stored: &with_locales,
            is_draft,
            applies_to_all,
            is_allowed,
            unpublish_all: unpublishes_all,
        };
        match resolved.resolve(&doc).await? {
            Some(status) => doc.insert("_status".into(), status),
            None => doc.shift_remove("_status"),
        };
    }
    let changes_all = !is_localized || applies_to_all;
    let has_locales = req.cms.config.localization.is_some();
    if has_locales && has_drafts && publishes_all && !unpublishes_all && changes_all {
        validate_all_locales(
            &req,
            &global,
            &doc,
            &with_locales,
            &hook_doc,
            override_access,
        )
        .await?;
    }

    let select = select_for(&req, &global, HookOperation::Update, args.select);
    if !is_draft {
        let one = locale_of(&req).filter(|locale| !changes_all && locale != "all");
        let published = match &one {
            Some(locale) => {
                let filter = match &access {
                    Access::Where(filter) => filter.clone(),
                    Access::Allow | Access::Deny => Where::default(),
                };
                let current = read_stored(&req, &global, Some("all".into()), filter).await?;
                published_in_locale(&req, &global.fields, &current, &doc, locale)
            }
            None => doc.clone(),
        };
        let updated = store(&req, &global, stored.is_stored, published, select.as_ref()).await?;
        if one.is_some() {
            for name in ["createdAt", "updatedAt"] {
                if let Some(time) = updated.get(name) {
                    doc.insert(name.into(), time.clone());
                }
            }
        } else {
            doc = updated;
        }
    }
    if global.versions.is_enabled() {
        let global_type = doc.get("globalType").cloned();
        let version = Save {
            doc,
            autosave: args.autosave,
            draft: is_draft,
            is_restored: false,
            unpublish: unpublishes_all && changes_all,
            select: select.as_ref(),
        };
        doc = save(&req, &global, version).await?;
        match global_type {
            Some(global_type) => doc.insert("globalType".into(), global_type),
            None => doc.shift_remove("globalType"),
        };
    }
    drop_unselected_type(select.as_ref(), &mut doc);

    let read = AfterReadFields {
        depth: args.depth.unwrap_or(req.cms.config.default_depth),
        draft: args.draft,
        fallback_locale: None,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, doc)
    };
    let doc = after_read(&req, read).await?;
    let hook_args = |doc| read_hook_args(&req, &global, override_access, doc);
    let doc = run_hooks(&global.hooks.after_read, doc, hook_args).await?;

    let data = Arc::new(data);
    let change = AfterChangeFields {
        entity,
        data: data.clone(),
        doc,
        draft: is_draft,
        operation: FieldOperation::Update,
        previous_doc: original_doc.clone(),
    };
    let doc = fields.after_change(req.clone(), change).await?;
    run_hooks(&global.hooks.after_change, doc, |doc| {
        GlobalAfterChangeArgs {
            doc,
            data: data.clone(),
            previous_doc: Some(original_doc.clone()),
            global: global.clone(),
            draft: is_draft,
            override_access,
            req: req.clone(),
        }
    })
    .await
}

fn check_access(req: &Req, access: &Access, stored: &Latest, is_draft: bool) -> Result<()> {
    if !matches!(access, Access::Where(_)) {
        return Ok(());
    }
    let is_version_refused = stored.has_version && !stored.can_access_version;
    let changes_stored = !is_draft || !stored.has_version;
    let is_stored_refused = stored.is_stored && !stored.can_access_stored;
    if is_version_refused || is_stored_refused && changes_stored {
        return Err(Error::forbidden(&req.i18n));
    }
    Ok(())
}

async fn validate_all_locales(
    req: &Req,
    global: &Global,
    doc: &Document,
    with_locales: &Arc<Document>,
    original_doc: &Arc<Document>,
    override_access: bool,
) -> Result<()> {
    let entity = EntityConfig::Global(global.clone());
    let args = ValidateLocales {
        entity: entity.clone(),
        data: Some(doc.clone()),
        is_locale_keyed: true,
        locales: Some(Locale::All.into()),
        operation: FieldOperation::Update,
    };
    let result = validate_locales(req, args, |pass, data| {
        let original_doc = if pass.locale == req.locale {
            original_doc.clone()
        } else {
            Arc::new(flatten_locale(&pass, &entity, with_locales))
        };
        let document = ValidateDocument {
            entity: entity.clone(),
            id: None,
            data: data.unwrap_or_default(),
            original_doc,
            doc_with_locales: with_locales.clone(),
            operation: FieldOperation::Update,
            override_access,
            skip_hooks: true,
        };
        Box::pin(async move { validate_document(&pass, document).await })
    })
    .await?;
    if !result.valid {
        let entity = Some(Entity::Global(&global.slug));
        return Err(Error::validation(&req.i18n, entity, None, result.errors));
    }
    Ok(())
}
