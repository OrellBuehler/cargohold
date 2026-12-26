use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, AfterChangeArgs, AfterChangeFields, AfterReadFields, BeforeChangeArgs,
    BeforeChangeFields, BeforeValidateArgs, BeforeValidateFields, Document, EntityConfig, Error,
    FieldOperation, FindVersionById, HookOperation, Id, Operation, OperationArgs, ReadHookArgs,
    Req, RestoreFiles, RestoreVersion, Result, Value, db, execute_access, field, now_iso,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use cargohold_query::{resolve_virtual_fields, select_for};
use http::StatusCode;

use super::{
    Collection,
    find_by_id::{find_version_by_id, is_missing},
};
use crate::{
    SaveVersion, db_context, latest_version,
    restore::{restored_statuses, validation_request},
    save_version,
};

pub(super) async fn restore_version(
    req: Req,
    collection: Collection,
    args: RestoreVersion,
) -> Result<Document> {
    const OPERATION: HookOperation = HookOperation::RestoreVersion;
    let has_files = collection.upload.is_enabled();
    let req = match has_files {
        true => without_upload(&req),
        false => req,
    };
    let override_access = args.override_access;
    let is_draft = args.draft;
    let changed = before_operation(&req, &collection, OPERATION, override_access, args.clone());
    let operation_args = OperationArgs::from(changed.await?);
    if is_missing(&req, &collection, &args.id) {
        return Err(Error::api(
            "Missing ID of version to restore.",
            StatusCode::BAD_REQUEST,
        ));
    }

    let ctx = db_context(&req);
    let query = db::Find {
        limit: Some(1),
        locale: Some("all".into()),
        pagination: false,
        filter: field("id").equals(args.id.clone()),
        ..db::Find::new(collection.slug.as_str())
    };
    let found = req.cms.db.find_versions(&ctx, query).await?;
    let version = found.docs.into_iter().next();
    let Some((id, content)) = version.and_then(content_of) else {
        return Err(Error::not_found(&req.i18n));
    };

    let mut filter = field("id").equals(id.clone());
    let mut missing = Error::not_found(&req.i18n);
    if !override_access {
        for status in restored_statuses(is_draft, content.get("_status")) {
            let access_args = AccessArgs {
                id: Some(id.clone()),
                data: Some(Arc::new(status)),
                ..AccessArgs::new(&req, &collection.slug)
            };
            let rule = collection.access.update.as_ref();
            if let Access::Where(access) = execute_access(rule, access_args, false).await? {
                let fields = &collection.flattened_fields;
                let access = resolve_virtual_fields(&req.cms.config, fields, access);
                filter = filter.and(access);
                missing = Error::forbidden(&req.i18n);
            }
        }
    }
    let find_stored = db::FindOne {
        locale: Some("all".into()),
        filter,
        ..db::FindOne::new(collection.slug.as_str())
    };
    let Some(stored) = req.cms.db.find_one(&ctx, find_stored.clone()).await? else {
        return Err(missing);
    };
    let is_trashed = stored.get("deletedAt").is_some_and(|time| !time.is_null());
    if collection.trash && is_trashed {
        return Err(Error::api(
            format!(
                "Cannot restore a version of a trashed document (ID: {id}). Restore the document first."
            ),
            StatusCode::FORBIDDEN,
        ));
    }
    if !override_access {
        let read = FindVersionById::new(collection.slug.as_str(), args.id)
            .depth(0)
            .trash(true);
        find_version_by_id(req.clone(), collection.clone(), read).await?;
    }

    let entity = EntityConfig::Collection(collection.clone());
    let previous = latest_version(&req, &collection, &id, find_stored).await?;
    let previous = Arc::new(previous.unwrap_or_default());
    let validation_req = validation_request(&req);
    let fields = &req.cms.operations.fields;
    let flattened = |doc: &Document| {
        let args = AfterReadFields {
            draft: is_draft,
            locale: validation_req.locale.clone(),
            override_access: true,
            show_hidden_fields: true,
            ..AfterReadFields::new(entity.clone(), doc.clone())
        };
        fields.after_read(req.clone(), args)
    };
    let original_doc = Arc::new(flattened(&previous).await?);
    let data = flattened(&content).await?;

    req.context.set("isRestoringVersion", true);
    let before_validate = BeforeValidateFields {
        entity: entity.clone(),
        id: Some(id.clone()),
        data,
        doc: Some(original_doc.clone()),
        doc_for_hooks: None,
        draft: is_draft,
        operation: FieldOperation::Update,
        override_access,
    };
    let validated = fields.before_validate(validation_req.clone(), before_validate);
    let data = validated.await?.data;
    let hooks = &collection.hooks;
    let data = run_hooks(&hooks.before_validate, data, |data| BeforeValidateArgs {
        data,
        original_doc: Some(original_doc.clone()),
        operation: Operation::Update,
        collection: collection.clone(),
        draft: is_draft,
        req: validation_req.clone(),
    })
    .await?;
    let mut data = run_hooks(&hooks.before_change, data, |data| BeforeChangeArgs {
        data,
        original_doc: Some(original_doc.clone()),
        operation: Operation::Update,
        collection: collection.clone(),
        draft: is_draft,
        override_access,
        override_lock: false,
        req: validation_req.clone(),
    })
    .await?;
    data.insert("id".into(), id.clone().into());
    let selected = Arc::new(content);
    let versions = collection.versions.get();
    let drafts = versions.and_then(|versions| versions.drafts.get());
    let change = BeforeChangeFields {
        entity: entity.clone(),
        id: Some(id.clone()),
        data,
        doc: original_doc,
        doc_with_locales: selected.clone(),
        draft: is_draft,
        fields_to_validate: None,
        is_validation: false,
        operation: FieldOperation::Update,
        override_access,
        skip_hooks: false,
        skip_validation: is_draft && !drafts.is_some_and(|drafts| drafts.validate),
    };
    let changed = fields.before_change(validation_req.clone(), change).await?;

    let mut doc = changed.data;
    doc.insert("updatedAt".into(), now_iso().into());
    if is_draft {
        doc.insert("_status".into(), "draft".into());
    }
    if collection.trash {
        doc.shift_remove("deletedAt");
    }
    if has_files {
        let restore = RestoreFiles {
            collection: collection.clone(),
            id: id.clone(),
            current: Document::clone(&previous),
            selected: Document::clone(&selected),
        };
        let files = &req.cms.operations.files;
        doc.extend(files.restore_files(validation_req.clone(), restore).await?);
    }
    if !is_draft {
        let update = db::UpdateOne {
            id: Some(id.clone()),
            is_restoring_version: true,
            ..db::UpdateOne::new(collection.slug.as_str(), doc)
        };
        let updated = req.cms.db.update_one(&ctx, update).await?;
        doc = updated.ok_or_else(|| Error::not_found(&req.i18n))?;
    }
    let version = SaveVersion {
        draft: is_draft,
        is_restored: true,
        ..SaveVersion::new(id, doc)
    };
    let doc = save_version(&validation_req, &collection, version).await?;

    let select = select_for(&collection, OPERATION, &req, args.select).map(Arc::new);
    let config = &req.cms.config;
    let read = AfterReadFields {
        depth: args
            .depth
            .unwrap_or(config.default_depth)
            .min(config.max_depth),
        fallback_locale: req.fallback_locale.clone(),
        locale: req.locale.clone(),
        override_access,
        populate: args.populate.map(Arc::new),
        select: select.clone(),
        show_hidden_fields: args.show_hidden_fields,
        ..AfterReadFields::new(entity.clone(), doc)
    };
    let doc = fields.after_read(req.clone(), read).await?;
    let doc = run_hooks(&hooks.after_read, doc, |doc| ReadHookArgs {
        doc,
        query: None,
        find_many: false,
        collection: collection.clone(),
        override_access,
        req: req.clone(),
    })
    .await?;
    let change = AfterChangeFields {
        entity,
        data: Arc::new(doc.clone()),
        doc,
        draft: is_draft,
        operation: FieldOperation::Update,
        previous_doc: previous.clone(),
    };
    let doc = fields.after_change(req.clone(), change).await?;
    let doc = run_hooks(&hooks.after_change, doc, |doc| AfterChangeArgs {
        data: Arc::new(doc.clone()),
        doc,
        previous_doc: Some(previous.clone()),
        operation: Operation::Update,
        collection: collection.clone(),
        draft: is_draft,
        override_access,
        select: select.clone(),
        req: req.clone(),
    })
    .await?;
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        doc,
    )
    .await
}

fn without_upload(req: &Req) -> Req {
    let mut query = Document::clone(&req.query);
    query.shift_remove("uploadEdits");
    req.with(|parts| {
        parts.file = None;
        parts.query = Arc::new(query);
    })
}

fn content_of(mut version: Document) -> Option<(Id, Document)> {
    let id = version.get("parent").and_then(Id::from_value)?;
    match version.shift_remove("version")? {
        Value::Object(content) => Some((id, content)),
        _ => None,
    }
}
