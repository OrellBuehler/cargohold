use cargohold_contracts::{
    Access, AccessArgs, AfterDeleteArgs, AfterReadFields, BeforeDeleteArgs, BulkError, BulkResult,
    Delete, Document, DocumentExt, EntityConfig, Error, HookOperation, Id, OperationArgs,
    ReadHookArgs, Req, Result, Value, db, execute_access, field,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use cargohold_query::check_access;
use http::StatusCode;

use crate::{Collection, db_context, reject_missing};

pub(crate) fn reject_disabled(collection: &Collection, override_access: bool) -> Result<()> {
    if collection.disable_bulk_delete && !override_access {
        return Err(Error::api(
            format!("Collection {} has disabled bulk delete", collection.slug),
            StatusCode::FORBIDDEN,
        ));
    }
    Ok(())
}

pub(crate) async fn delete(req: Req, collection: Collection, args: Delete) -> Result<BulkResult> {
    let override_access = args.override_access;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::Delete,
        override_access,
        args,
    )
    .await?;
    reject_missing(
        &collection,
        &[
            (args.populate.is_some(), "populate"),
            (args.select.is_some(), "select"),
            (args.trash || collection.trash, "trash"),
        ],
    )?;
    let operation_args = OperationArgs::from(args.clone());
    let Some(mut filter) = args.filter.clone() else {
        return Err(Error::api(
            "Missing 'where' query of documents to delete.",
            StatusCode::BAD_REQUEST,
        ));
    };
    if !override_access {
        let access_args = AccessArgs::new(&req, &collection.slug);
        let access = execute_access(collection.access.delete.as_ref(), access_args, false).await?;
        check_access(&collection.flattened_fields, &filter, None)?;
        if let Access::Where(access) = access {
            filter = filter.and(access);
        }
    }

    let ctx = db_context(&req);
    let found = db::Find {
        filter,
        ..db::Find::new(collection.slug.as_str()).pagination(false)
    };
    let mut result = BulkResult::default();
    let mut deletable = Vec::new();
    for doc in req.cms.db.find(&ctx, found).await?.docs {
        let Some(id) = doc.id() else { continue };
        match run_before_delete(&req, &collection, &id, &args).await {
            Ok(()) => deletable.push((id, doc)),
            Err(error) => result.errors.push(bulk_error(&req, id, &error)),
        }
    }
    if !deletable.is_empty() {
        let ids: Vec<Value> = deletable.iter().map(|(id, _)| id.clone().into()).collect();
        let args = db::DeleteMany::new(collection.slug.as_str()).filter(field("id").is_in(ids));
        req.cms.db.delete_many(&ctx, args).await?;
    }
    for (id, doc) in deletable {
        match run_after_delete(&req, &collection, &id, doc, &args).await {
            Ok(doc) => result.docs.push(doc),
            Err(error) => result.errors.push(bulk_error(&req, id, &error)),
        }
    }
    after_operation(
        &req,
        &collection,
        HookOperation::Delete,
        override_access,
        &operation_args,
        result,
    )
    .await
}

fn bulk_error(req: &Req, id: Id, error: &Error) -> BulkError {
    BulkError {
        id,
        is_public: req.cms.config.debug || error.is_public,
        message: error.message.clone(),
    }
}

async fn run_before_delete(
    req: &Req,
    collection: &Collection,
    id: &Id,
    args: &Delete,
) -> Result<()> {
    for hook in &collection.hooks.before_delete {
        hook.call(BeforeDeleteArgs {
            id: id.clone(),
            collection: collection.clone(),
            override_access: args.override_access,
            override_lock: args.override_lock,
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
    args: &Delete,
) -> Result<Document> {
    let entity = EntityConfig::Collection(collection.clone());
    let doc = req
        .cms
        .operations
        .fields
        .after_read(
            req.clone(),
            AfterReadFields {
                depth: args.depth.unwrap_or(req.cms.config.default_depth),
                fallback_locale: req.fallback_locale.clone(),
                locale: req.locale.clone(),
                override_access: args.override_access,
                show_hidden_fields: args.show_hidden_fields,
                ..AfterReadFields::new(entity, doc)
            },
        )
        .await?;
    let doc = run_hooks(&collection.hooks.after_read, doc, |doc| ReadHookArgs {
        doc,
        query: None,
        find_many: false,
        collection: collection.clone(),
        override_access: args.override_access,
        req: req.clone(),
    })
    .await?;
    run_hooks(&collection.hooks.after_delete, doc, |doc| AfterDeleteArgs {
        id: id.clone(),
        doc,
        collection: collection.clone(),
        req: req.clone(),
    })
    .await
}
