use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, AfterChangeArgs, AfterChangeFields, AfterReadFields, BeforeChangeArgs,
    BeforeChangeFields, BeforeValidateArgs, BeforeValidateFields, Create, Document, DocumentExt,
    EntityConfig, FieldOperation, HookOperation, Operation, OperationArgs, ReadHookArgs, Req,
    Result, db, execute_access,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};

use crate::{Collection, db_context, reject_missing, users::with_password_hash};

pub(crate) async fn create(req: Req, collection: Collection, args: Create) -> Result<Document> {
    let override_access = args.override_access;
    let args = before_operation(
        &req,
        &collection,
        HookOperation::Create,
        override_access,
        args,
    )
    .await?;
    reject_missing(
        &collection,
        &[
            (args.autosave, "autosave"),
            (args.draft, "writing drafts"),
            (args.duplicate_from_id.is_some(), "duplicate"),
            (args.populate.is_some(), "populate"),
            (args.publish_all_locales, "publishing all locales"),
            (args.select.is_some(), "select"),
        ],
    )?;
    let operation_args = OperationArgs::from(args.clone());
    let entity = EntityConfig::Collection(collection.clone());
    let fields = &req.cms.operations.fields;
    let nothing = Arc::new(Document::new());

    if !override_access {
        let access_args = AccessArgs {
            data: Some(Arc::new(args.data.clone())),
            ..AccessArgs::new(&req, &collection.slug)
        };
        execute_access(collection.access.create.as_ref(), access_args, false).await?;
    }

    let data = fields
        .before_validate(
            req.clone(),
            BeforeValidateFields {
                entity: entity.clone(),
                id: None,
                data: args.data,
                doc: None,
                doc_for_hooks: None,
                draft: false,
                operation: FieldOperation::Create,
                override_access,
            },
        )
        .await?
        .data;
    let data = run_hooks(&collection.hooks.before_validate, data, |data| {
        BeforeValidateArgs {
            data,
            original_doc: Some(nothing.clone()),
            operation: Operation::Create,
            collection: collection.clone(),
            draft: false,
            req: req.clone(),
        }
    })
    .await?;
    let data = run_hooks(&collection.hooks.before_change, data, |data| {
        BeforeChangeArgs {
            data,
            original_doc: Some(nothing.clone()),
            operation: Operation::Create,
            collection: collection.clone(),
            draft: false,
            override_access,
            override_lock: false,
            req: req.clone(),
        }
    })
    .await?;
    let data = fields
        .before_change(
            req.clone(),
            BeforeChangeFields {
                entity: entity.clone(),
                id: None,
                data,
                doc: nothing.clone(),
                doc_with_locales: nothing.clone(),
                draft: false,
                fields_to_validate: None,
                is_validation: false,
                operation: FieldOperation::Create,
                override_access,
                skip_hooks: false,
                skip_validation: false,
            },
        )
        .await?
        .data;

    let stored = with_password_hash(&req, &collection, data.clone()).await?;
    let mut doc = req
        .cms
        .db
        .create(
            &db_context(&req),
            db::Create {
                custom_id: collection.custom_id_type.and_then(|_| data.id()),
                ..db::Create::new(collection.slug.as_str(), stored)
            },
        )
        .await?;
    if collection.auth.is_enabled() {
        doc.insert("collection".into(), collection.slug.as_str().into());
    }

    let doc = fields
        .after_read(
            req.clone(),
            AfterReadFields {
                depth: args.depth.unwrap_or(req.cms.config.default_depth),
                fallback_locale: req.fallback_locale.clone(),
                locale: req.locale.clone(),
                override_access,
                show_hidden_fields: args.show_hidden_fields,
                ..AfterReadFields::new(entity.clone(), doc)
            },
        )
        .await?;
    let doc = run_hooks(&collection.hooks.after_read, doc, |doc| ReadHookArgs {
        doc,
        query: None,
        find_many: false,
        collection: collection.clone(),
        override_access,
        req: req.clone(),
    })
    .await?;
    let data = Arc::new(data);
    let doc = fields
        .after_change(
            req.clone(),
            AfterChangeFields {
                entity,
                data: data.clone(),
                doc,
                draft: false,
                operation: FieldOperation::Create,
                previous_doc: nothing.clone(),
            },
        )
        .await?;
    let doc = run_hooks(&collection.hooks.after_change, doc, |doc| AfterChangeArgs {
        doc,
        data: data.clone(),
        previous_doc: Some(nothing.clone()),
        operation: Operation::Create,
        collection: collection.clone(),
        draft: false,
        override_access,
        select: None,
        req: req.clone(),
    })
    .await?;
    after_operation(
        &req,
        &collection,
        HookOperation::Create,
        override_access,
        &operation_args,
        doc,
    )
    .await
}
