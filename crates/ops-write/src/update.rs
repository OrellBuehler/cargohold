use std::sync::Arc;

use cargohold_auth::{change_password, ensure_username_or_email};
use cargohold_contracts::{
    AfterReadFields, BulkResult, Document, DocumentExt, EntityConfig, Error, HookOperation, Id,
    OperationArgs, Req, Result, Update, UpdateById, Value, Where, db, field, js_date_string,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::{
    QueryCheck, append_version, draft_sort, exclude_trashed, select_for, sort_for,
};
use cargohold_versions::{
    LocalizedStatus, SaveVersion, StatusIntent, StatusRequest, has_drafts, has_status_by_locale,
    latest_version, published_in_locale, save_version,
};
use http::StatusCode;

use crate::{
    Collection, access_filter,
    bulk::{Bulk, bulk_error, lost_transaction, run_bulk},
    change::{Change, Changed, drafts},
    check_filter, db_context,
    delete::locale,
    locks::{delete_locks, locked_ids, now_milliseconds},
    read::{ReadOptions, with_collection},
    reject_uploads,
    rows::with_fresh_row_ids,
    validate::{Stored, check_all_locales},
};

fn prepare(
    req: &Req,
    collection: &Collection,
    data: &mut Document,
    request: StatusRequest,
) -> Result<Option<StatusIntent>> {
    request.check()?;
    let status = request.status(req, drafts(collection), req.locale.as_ref());
    Ok(StatusIntent::set(data, status))
}

fn reconcile(
    req: &Req,
    collection: &Collection,
    data: &mut Document,
    request: &mut StatusRequest,
    intent: Option<StatusIntent>,
) -> Result<()> {
    reject_uploads(collection)?;
    request.check()?;
    let status = request.status(req, drafts(collection), req.locale.as_ref());
    if StatusIntent::reconcile(intent, data, status) != status {
        request.publish_all = Some(false);
        request.unpublish_all = false;
    }
    Ok(())
}

fn has_password(collection: &Collection) -> bool {
    let strategy = collection
        .auth
        .get()
        .map(|auth| &auth.disable_local_strategy);
    strategy.is_some_and(|disabled| {
        !disabled.is_enabled() || disabled.get().is_some_and(|options| options.enable_fields)
    })
}

fn is_present(value: Option<&Value>) -> bool {
    value.is_some_and(|value| !value.is_null())
}

fn is_trashing(collection: &Collection, data: &Document) -> bool {
    collection.trash && is_present(data.get("deletedAt"))
}

pub(crate) async fn update_by_id(
    req: Req,
    collection: Collection,
    mut args: UpdateById,
) -> Result<Document> {
    let override_access = args.override_access;
    let request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    let intent = prepare(&req, &collection, &mut args.data, request)?;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::UpdateById,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    let mut request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    let UpdateById { id, mut data, .. } = args;
    if matches!(&id, Id::Text(id) if id.is_empty()) || id == Id::Number(0) {
        return Err(Error::api(
            "Missing ID of document to update.",
            StatusCode::BAD_REQUEST,
        ));
    }
    reconcile(&req, &collection, &mut data, &mut request, intent)?;
    let options = Update {
        autosave: args.autosave,
        depth: args.depth,
        draft: args.draft,
        override_access,
        override_lock: args.override_lock,
        populate: args.populate,
        publish_all_locales: request.publish_all,
        select: args.select,
        show_hidden_fields: args.show_hidden_fields,
        trash: args.trash,
        unpublish_all_locales: request.unpublish_all,
        ..Update::new(args.collection, Document::new())
    };

    let mut missing = Error::not_found(&req.i18n);
    let mut filter = field("id").equals(id.clone());
    if !override_access {
        let rule = collection.access.update.as_ref();
        if let Some(access) = access_filter(&req, &collection, rule, Some(&id), Some(&data)).await?
        {
            missing = Error::forbidden(&req.i18n);
            filter = filter.and(access);
        }
        let trash = trash_access(&req, &collection, Some(&id), &data).await?;
        filter = filter.and(trash);
    }
    let found = db::FindOne {
        locale: locale(&req),
        filter: exclude_trashed(&collection, args.trash, filter),
        ..db::FindOne::new(collection.slug.as_str())
    };
    let Some(existing) = latest_version(&req, &collection, &id, found).await? else {
        return Err(missing);
    };

    let doc = update_document(&req, &collection, id, existing, data, &options).await?;
    after_operation(
        &req,
        &collection,
        HookOperation::UpdateById,
        override_access,
        &operation_args,
        doc,
    )
    .await
}

async fn trash_access(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    data: &Document,
) -> Result<Where> {
    if !is_trashing(collection, data) {
        return Ok(Where::default());
    }
    let rule = collection.access.delete.as_ref();
    let access = access_filter(req, collection, rule, id, Some(data)).await?;
    Ok(access.unwrap_or_default())
}

pub(crate) async fn update(req: Req, collection: Collection, args: Update) -> Result<BulkResult> {
    if collection.disable_bulk_edit && !args.override_access {
        return Err(Error::api(
            format!("Collection {} has disabled bulk edit", collection.slug),
            StatusCode::FORBIDDEN,
        ));
    }
    let override_access = args.override_access;
    let no_transaction = args.disable_transaction;
    run_bulk(
        req,
        &collection.clone(),
        HookOperation::Update,
        override_access,
        no_transaction,
        |req| update_documents(req, collection, args),
    )
    .await
}

async fn update_documents(req: Req, collection: Collection, mut args: Update) -> Result<Bulk> {
    let override_access = args.override_access;
    let request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    let intent = prepare(&req, &collection, &mut args.data, request)?;
    let mut args = before_operation(
        &req,
        &collection,
        HookOperation::Update,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    let mut request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    reconcile(&req, &collection, &mut args.data, &mut request, intent)?;
    args.publish_all_locales = request.publish_all;
    args.unpublish_all_locales = request.unpublish_all;
    let Some(filter) = args.filter.clone() else {
        return Err(Error::api(
            "Missing 'where' query of documents to update.",
            StatusCode::BAD_REQUEST,
        ));
    };

    let mut access = Where::default();
    if !override_access {
        let rule = collection.access.update.as_ref();
        let allowed = access_filter(&req, &collection, rule, None, Some(&args.data)).await?;
        let trash = trash_access(&req, &collection, None, &args.data).await?;
        access = allowed.unwrap_or_default().and(trash);
    }
    let filter = check_filter(&req, &collection, filter, override_access).await?;
    let sort = sort_for(&collection, args.sort.clone());
    QueryCheck::new(&req, override_access)
        .sort(&collection, sort.as_ref())
        .await?;
    let found = db::Find {
        limit: args.limit,
        locale: locale(&req),
        sort,
        filter: exclude_trashed(&collection, args.trash, filter.and(access)),
        ..db::Find::new(collection.slug.as_str()).pagination(false)
    };
    let is_trashing = is_trashing(&collection, &args.data);
    let docs = if has_drafts(&collection) && (args.draft || is_trashing) {
        let drafts = db::Find {
            sort: Some(draft_sort(found.sort.as_ref())),
            filter: append_version(found.filter),
            ..found
        };
        req.cms
            .db
            .query_drafts(&db_context(&req), drafts)
            .await?
            .docs
    } else {
        req.cms.db.find(&db_context(&req), found).await?.docs
    };

    let mut result = BulkResult::default();
    let mut updated_ids = Vec::new();
    for existing in docs {
        let Some(id) = existing.id() else {
            continue;
        };
        let config = &req.cms.config;
        let data = with_fresh_row_ids(config, &collection, args.data.clone(), &existing);
        let updated = if req.cms.db.bulk_operations_single_transaction() {
            req.transaction(async |req| {
                update_document(&req, &collection, id.clone(), existing, data, &args).await
            })
            .await
        } else {
            update_document(&req, &collection, id.clone(), existing, data, &args).await
        };
        match updated {
            Ok(doc) => {
                result.docs.push(doc);
                updated_ids.push(id);
            }
            Err(error) => result.errors.push(bulk_error(&req, id, &error)),
        }
    }
    let failure = lost_transaction(&req, &collection, &result).await;
    if let Some(error) = &failure {
        result.docs.clear();
        let lost = updated_ids.into_iter();
        result
            .errors
            .extend(lost.map(|id| bulk_error(&req, id, error)));
    }
    Ok(Bulk {
        args: operation_args,
        result,
        failure,
    })
}

async fn update_document(
    req: &Req,
    collection: &Collection,
    id: Id,
    existing: Document,
    mut data: Document,
    args: &Update,
) -> Result<Document> {
    let is_draft =
        args.draft && has_drafts(collection) && data.text("_status") != Some("published");
    let request = StatusRequest::new(
        args.draft,
        args.publish_all_locales,
        args.unpublish_all_locales,
    );
    let status = request.status(req, drafts(collection), req.locale.as_ref());
    if let Some(status) = status.or_else(|| is_draft.then_some("draft")) {
        data.insert("_status".into(), status.into());
    }
    let ids = std::slice::from_ref(&id);
    if !locked_ids(req, collection, ids, args.override_lock)
        .await?
        .is_empty()
    {
        return Err(Error::locked(format!(
            "Document with ID {id} is currently locked by another user and cannot be updated."
        )));
    }
    delete_locks(req, collection, ids).await?;

    let read = AfterReadFields {
        draft: args.draft,
        locale: req.locale.clone(),
        override_access: true,
        show_hidden_fields: true,
        ..AfterReadFields::new(
            EntityConfig::Collection(collection.clone()),
            existing.clone(),
        )
    };
    let fields = &req.cms.operations.fields;
    let original_doc = fields.after_read(req.clone(), read).await?;
    let is_trashed = is_present(original_doc.get("deletedAt"));
    let limits_validation = args.unpublish_all_locales
        || is_trashing(collection, &data)
        || collection.trash && is_trashed && data.text("_status") != Some("published");
    let fields_to_validate = limits_validation.then(|| {
        data.keys()
            .map(|key| key.split('.').next().unwrap_or(key).into())
            .collect()
    });
    ensure_username_or_email(req, collection, &data, Some(&original_doc))?;

    let change = Change {
        req: req.clone(),
        collection: collection.clone(),
        id: Some(id.clone()),
        original_doc: Arc::new(original_doc),
        doc_with_locales: Arc::new(existing),
        status_for_all: status,
        fields_to_validate,
        is_draft,
        override_access: args.override_access,
        override_lock: args.override_lock,
    };
    let Changed {
        mut data,
        original_doc,
        with_locales: mut doc,
        status: changed,
    } = change.before(data).await?;
    let stored = &change.doc_with_locales;
    let is_localized = has_status_by_locale(req, drafts(collection));
    if status.is_some()
        && !changed.applies_to_all
        && !changed.is_given
        && let Some(statuses) = stored.get("_status").filter(|status| status.is_object())
    {
        doc.insert("_status".into(), statuses.clone());
    }
    if is_localized {
        let resolved = LocalizedStatus {
            req,
            fields: &collection.fields,
            stored,
            is_draft,
            applies_to_all: changed.applies_to_all,
            is_allowed: changed.is_allowed,
            unpublish_all: args.unpublish_all_locales,
        };
        match resolved.resolve(&doc).await? {
            Some(status) => doc.insert("_status".into(), status),
            None => doc.shift_remove("_status"),
        };
    }
    let applies_to_all = changed.applies_to_all;
    if request.validates_all(req, drafts(collection), req.locale.as_ref(), applies_to_all) {
        let stored = Stored {
            doc_with_locales: stored.clone(),
            original_doc,
            locale: req.locale.clone(),
        };
        check_all_locales(
            req,
            collection,
            Some(&id),
            &doc,
            stored,
            args.override_access,
        )
        .await?;
    }
    let password = has_password(collection)
        .then(|| doc.shift_remove("password"))
        .flatten();
    if !is_draft {
        let locale = locale(req);
        let one = match &locale {
            Some(one) if is_localized && one != "all" && !changed.applies_to_all => Some(one),
            _ => None,
        };
        let mut published = match one {
            Some(one) => {
                let current = db::FindOne {
                    locale: Some("all".into()),
                    filter: field("id").equals(id.clone()),
                    ..db::FindOne::new(collection.slug.as_str())
                };
                let current = req.cms.db.find_one(&db_context(req), current).await?;
                let current = current.unwrap_or_default();
                published_in_locale(req, &collection.fields, &current, &doc, one)
            }
            None => doc.clone(),
        };
        if let Some(Value::String(password)) = password.filter(|text| *text != "") {
            data.shift_remove("password");
            change_password(req, collection, stored, &mut published, &password).await?;
        }
        let now = js_date_string(now_milliseconds());
        published.insert("updatedAt".into(), now.as_str().into());
        let is_partial = one.is_some();
        let update = db::UpdateOne {
            id: Some(id.clone()),
            locale,
            ..db::UpdateOne::new(collection.slug.as_str(), published)
        };
        let updated = req.cms.db.update_one(&db_context(req), update).await?;
        let updated = updated.ok_or_else(|| Error::not_found(&req.i18n))?;
        match is_partial {
            true => doc.insert("updatedAt".into(), now.into()),
            false => {
                doc = updated;
                None
            }
        };
    }
    if collection.versions.is_enabled() {
        let version = SaveVersion {
            autosave: args.autosave,
            draft: is_draft,
            unpublish: args.unpublish_all_locales && (!is_localized || changed.applies_to_all),
            ..SaveVersion::new(id, doc)
        };
        doc = save_version(req, collection, version).await?;
    }
    let options = ReadOptions {
        depth: args.depth,
        draft: args.draft,
        override_access: args.override_access,
        populate: args.populate.clone().map(Arc::new),
        select: select_for(collection, HookOperation::Update, req, args.select.clone())
            .map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
    };
    let doc = change.after(data, doc, &options).await?;
    Ok(with_collection(collection, doc))
}
