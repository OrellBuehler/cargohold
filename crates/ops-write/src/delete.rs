use std::sync::Arc;

use cargohold_contracts::{
    AfterDeleteArgs, BeforeDeleteArgs, BulkError, BulkResult, Delete, DeleteById, Document,
    DocumentExt, Error, HookOperation, Id, OperationArgs, Req, Result, Value, Where, db, field,
};
use cargohold_files::delete_files;
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use cargohold_query::{exclude_trashed, select_for};
use http::StatusCode;

use crate::{
    Collection, access_filter,
    bulk::{Bulk, bulk_error, run_bulk},
    check_filter,
    cleanup::{delete_preferences, delete_versions},
    db_context,
    locks::{delete_locks, locked_ids},
    read::{ReadOptions, after_read, with_collection},
};

fn locked_error(id: &Id) -> Error {
    Error::locked(format!(
        "Document with ID {id} is currently locked and cannot be deleted."
    ))
}

pub(crate) async fn delete_by_id(
    req: Req,
    collection: Collection,
    args: DeleteById,
) -> Result<Document> {
    let override_access = args.override_access;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::DeleteById,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    let id = args.id;

    let access = if override_access {
        None
    } else {
        let rule = collection.access.delete.as_ref();
        access_filter(&req, &collection, rule, Some(&id), None).await?
    };
    let missing = match access {
        Some(_) => Error::forbidden(&req.i18n),
        None => Error::not_found(&req.i18n),
    };
    let filter = field("id")
        .equals(id.clone())
        .and(access.unwrap_or_default());
    let found = db::FindOne {
        locale: locale(&req),
        filter: exclude_trashed(&collection, args.trash, filter),
        ..db::FindOne::new(collection.slug.as_str())
    };
    let ctx = db_context(&req);
    let found = req.cms.db.find_one(&ctx, found).await?;
    let Some((id, found)) = found.and_then(|doc| Some((doc.id()?, doc))) else {
        return Err(missing);
    };

    let ids = std::slice::from_ref(&id);
    run_before_delete(&req, &collection, &id, override_access, args.override_lock).await?;
    if !locked_ids(&req, &collection, ids, args.override_lock)
        .await?
        .is_empty()
    {
        return Err(locked_error(&id));
    }
    delete_locks(&req, &collection, ids).await?;
    delete_files(&req, &collection, &id, &found).await?;
    delete_versions(&req, &collection, ids).await?;
    let deleted =
        db::DeleteOne::new(collection.slug.as_str()).filter(field("id").equals(id.clone()));
    let Some(doc) = req.cms.db.delete_one(&ctx, deleted).await? else {
        return Err(missing);
    };
    delete_preferences(&req, &collection, ids).await?;

    let options = ReadOptions {
        depth: args.depth,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select_for(&collection, HookOperation::Delete, &req, args.select).map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..ReadOptions::default()
    };
    let doc = run_after_delete(&req, &collection, &id, doc, &options).await?;
    after_operation(
        &req,
        &collection,
        HookOperation::DeleteById,
        override_access,
        &operation_args,
        doc,
    )
    .await
}

pub(crate) async fn delete(req: Req, collection: Collection, args: Delete) -> Result<BulkResult> {
    let override_access = args.override_access;
    if collection.disable_bulk_delete && !override_access {
        return Err(Error::api(
            format!("Collection {} has disabled bulk delete", collection.slug),
            StatusCode::FORBIDDEN,
        ));
    }
    let no_transaction = args.disable_transaction;
    run_bulk(
        req,
        &collection,
        HookOperation::Delete,
        override_access,
        no_transaction,
        async |req| delete_documents(&req, &collection, args).await,
    )
    .await
}

async fn delete_documents(req: &Req, collection: &Collection, args: Delete) -> Result<Bulk> {
    let override_access = args.override_access;
    let args = before_operation(
        req,
        collection,
        HookOperation::Delete,
        override_access,
        args,
    )
    .await?;
    let operation_args = OperationArgs::from(args.clone());
    let Some(filter) = args.filter.clone() else {
        return Err(Error::api(
            "Missing 'where' query of documents to delete.",
            StatusCode::BAD_REQUEST,
        ));
    };
    let mut access = Where::default();
    if !override_access {
        let rule = collection.access.delete.as_ref();
        let allowed = access_filter(req, collection, rule, None, None).await?;
        access = allowed.unwrap_or_default();
    }
    let filter = check_filter(req, collection, filter, override_access)
        .await?
        .and(access);
    let found = db::Find {
        locale: locale(req),
        filter: exclude_trashed(collection, args.trash, filter),
        ..db::Find::new(collection.slug.as_str()).pagination(false)
    };
    let docs: Vec<_> = req
        .cms
        .db
        .find(&db_context(req), found)
        .await?
        .docs
        .into_iter()
        .filter_map(|doc| Some((doc.id()?, doc)))
        .collect();

    let ids: Vec<_> = docs.iter().map(|(id, _)| id.clone()).collect();
    let mut result = BulkResult::default();
    let mut failure = None;
    if req.cms.db.bulk_operations_single_transaction() {
        for doc in docs {
            let id = doc.0.clone();
            let deleted = req
                .transaction(async |req| {
                    let mut one = BulkResult::default();
                    let docs = vec![doc];
                    let failure = delete_batch(&req, collection, docs, &args, &mut one).await?;
                    if let Some(error) = failure {
                        return Err(error);
                    }
                    if let Some(refused) = one.errors.pop() {
                        let mut error = Error::internal(refused.message);
                        error.is_public = refused.is_public;
                        return Err(error);
                    }
                    Ok(one.docs)
                })
                .await;
            match deleted {
                Ok(docs) => result.docs.extend(docs),
                Err(error) => result.errors.push(bulk_error(req, id, &error)),
            }
        }
    } else {
        failure = delete_batch(req, collection, docs, &args, &mut result).await?;
    }
    if failure.is_none() && !ids.is_empty() {
        delete_preferences(req, collection, &ids).await?;
    }
    Ok(Bulk {
        args: operation_args,
        result,
        failure,
    })
}

async fn delete_batch(
    req: &Req,
    collection: &Collection,
    docs: Vec<(Id, Document)>,
    args: &Delete,
    result: &mut BulkResult,
) -> Result<Option<Error>> {
    let ids: Vec<_> = docs.iter().map(|(id, _)| id.clone()).collect();
    let locked = locked_ids(req, collection, &ids, args.override_lock).await?;
    let (locked, unlocked): (Vec<_>, Vec<_>) = docs
        .into_iter()
        .partition(|(id, _)| locked.contains(&id.to_string()));
    for (id, _) in locked {
        let error = locked_error(&id);
        result.errors.push(bulk_error(req, id, &error));
    }
    let ids: Vec<_> = unlocked.iter().map(|(id, _)| id.clone()).collect();
    delete_locks(req, collection, &ids).await?;

    let mut deletable = Vec::new();
    for (id, doc) in unlocked {
        let hooks = run_before_delete(
            req,
            collection,
            &id,
            args.override_access,
            args.override_lock,
        );
        let prepared = async {
            hooks.await?;
            delete_files(req, collection, &id, &doc).await
        };
        match prepared.await {
            Ok(()) => deletable.push((id, doc)),
            Err(error) => result.errors.push(bulk_error(req, id, &error)),
        }
    }
    if deletable.is_empty() {
        return Ok(None);
    }

    let ids: Vec<_> = deletable.iter().map(|(id, _)| id.clone()).collect();
    delete_versions(req, collection, &ids).await?;
    let values: Vec<Value> = ids.iter().cloned().map(Value::from).collect();
    let deleted = db::DeleteMany::new(collection.slug.as_str()).filter(field("id").is_in(values));
    if let Err(error) = req.cms.db.delete_many(&db_context(req), deleted).await {
        let message = format!(
            "Bulk delete failed for this batch of {} documents: {}",
            ids.len(),
            error.message
        );
        result.errors.extend(ids.into_iter().map(|id| BulkError {
            message: message.clone(),
            ..bulk_error(req, id, &error)
        }));
        return Ok(Some(error));
    }

    let options = ReadOptions {
        depth: args.depth,
        override_access: args.override_access,
        populate: args.populate.clone().map(Arc::new),
        select: select_for(collection, HookOperation::Delete, req, args.select.clone())
            .map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..ReadOptions::default()
    };
    for (id, doc) in deletable {
        match run_after_delete(req, collection, &id, doc, &options).await {
            Ok(doc) => result.docs.push(doc),
            Err(error) => result.errors.push(bulk_error(req, id, &error)),
        }
    }
    Ok(None)
}

pub(crate) fn locale(req: &Req) -> Option<String> {
    req.locale.as_ref().map(|locale| locale.as_str().into())
}

async fn run_before_delete(
    req: &Req,
    collection: &Collection,
    id: &Id,
    override_access: bool,
    override_lock: bool,
) -> Result<()> {
    for hook in &collection.hooks.before_delete {
        hook.call(BeforeDeleteArgs {
            id: id.clone(),
            collection: collection.clone(),
            override_access,
            override_lock,
            req: req.clone(),
        })
        .await?;
    }
    Ok(())
}

async fn run_after_delete(
    req: &Req,
    collection: &Collection,
    id: &Id,
    doc: Document,
    options: &ReadOptions,
) -> Result<Document> {
    let doc = with_collection(collection, doc);
    let doc = after_read(req, collection, doc, options).await?;
    run_hooks(&collection.hooks.after_delete, doc, |doc| AfterDeleteArgs {
        id: id.clone(),
        doc,
        collection: collection.clone(),
        req: req.clone(),
    })
    .await
}
