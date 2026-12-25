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
use cargohold_versions::{SaveVersion, has_drafts, latest_version, save_version};
use http::StatusCode;

use crate::{
    Collection, access_filter,
    change::{Change, Changed, has_status_by_locale},
    check_filter, db_context,
    delete::{bulk_error, locale},
    in_transaction,
    locks::{delete_locks, locked_ids, now_milliseconds},
    read::{ReadOptions, with_collection},
    reject_missing,
    rows::with_fresh_row_ids,
};

fn reject_options(req: &Req, collection: &Collection, args: &Update) -> Result<()> {
    if args.publish_all_locales == Some(true) && args.unpublish_all_locales {
        return Err(Error::api(
            "publishAllLocales and unpublishAllLocales cannot both be true.",
            StatusCode::BAD_REQUEST,
        ));
    }
    reject_missing(
        collection,
        &[(
            has_status_by_locale(req, collection),
            "a status per language",
        )],
    )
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
    args: UpdateById,
) -> Result<Document> {
    let override_access = args.override_access;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::UpdateById,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    let UpdateById { id, data, .. } = args;
    let options = Update {
        autosave: args.autosave,
        depth: args.depth,
        draft: args.draft,
        override_access,
        override_lock: args.override_lock,
        populate: args.populate,
        publish_all_locales: args.publish_all_locales,
        select: args.select,
        show_hidden_fields: args.show_hidden_fields,
        trash: args.trash,
        unpublish_all_locales: args.unpublish_all_locales,
        ..Update::new(args.collection, Document::new())
    };
    reject_options(&req, &collection, &options)?;
    if matches!(&id, Id::Text(id) if id.is_empty()) || id == Id::Number(0) {
        return Err(Error::api(
            "Missing ID of document to update.",
            StatusCode::BAD_REQUEST,
        ));
    }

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
    let no_transaction =
        args.disable_transaction || req.cms.db.bulk_operations_single_transaction();
    in_transaction(req, no_transaction, |req| {
        update_documents(req, collection, args)
    })
    .await
}

async fn update_documents(req: Req, collection: Collection, args: Update) -> Result<BulkResult> {
    let override_access = args.override_access;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::Update,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    reject_options(&req, &collection, &args)?;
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
            Ok(doc) => result.docs.push(doc),
            Err(error) => result.errors.push(bulk_error(&req, id, &error)),
        }
    }
    after_operation(
        &req,
        &collection,
        HookOperation::Update,
        override_access,
        &operation_args,
        result,
    )
    .await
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
    if is_draft {
        data.insert("_status".into(), "draft".into());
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
        fields_to_validate,
        is_draft,
        override_access: args.override_access,
        override_lock: args.override_lock,
    };
    let Changed {
        mut data,
        with_locales: mut doc,
    } = change.before(data).await?;
    let password = has_password(collection)
        .then(|| doc.shift_remove("password"))
        .flatten();
    if !is_draft {
        if let Some(Value::String(password)) = password.filter(|text| *text != "") {
            data.shift_remove("password");
            let stored = &change.doc_with_locales;
            change_password(req, collection, stored, &mut doc, &password).await?;
        }
        let now = js_date_string(now_milliseconds());
        doc.insert("updatedAt".into(), now.into());
        let update = db::UpdateOne {
            id: Some(id.clone()),
            locale: locale(req),
            ..db::UpdateOne::new(collection.slug.as_str(), doc)
        };
        let updated = req.cms.db.update_one(&db_context(req), update).await?;
        doc = updated.ok_or_else(|| Error::not_found(&req.i18n))?;
    }
    if collection.versions.is_enabled() {
        let version = SaveVersion {
            autosave: args.autosave,
            draft: is_draft,
            unpublish: args.unpublish_all_locales,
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
