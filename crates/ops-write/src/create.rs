use std::sync::Arc;

use cargohold_auth::{ensure_username_or_email, register, send_verification_email};
use cargohold_contracts::{
    AccessArgs, Create, Document, DocumentExt, Error, HookOperation, OperationArgs, Req, Result,
    db, execute_access,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::select_for;
use cargohold_versions::{SaveVersion, has_drafts, save_version};

use crate::{
    Collection,
    change::{Change, Changed, has_status_by_locale},
    db_context,
    read::{ReadOptions, with_collection},
    reject_missing,
};

pub(crate) async fn create(req: Req, collection: Collection, args: Create) -> Result<Document> {
    let override_access = args.override_access;
    ensure_username_or_email(&req, &collection, &args.data, None)?;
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
            (args.duplicate_from_id.is_some(), "duplicate"),
            (
                has_status_by_locale(&req, &collection),
                "a status per language",
            ),
        ],
    )?;
    let is_draft = args.draft && has_drafts(&collection);
    let mut args = args;
    if is_draft {
        args.data.insert("_status".into(), "draft".into());
    }
    let operation_args = OperationArgs::from(args.clone());
    if !override_access {
        let access_args = AccessArgs {
            data: Some(Arc::new(args.data.clone())),
            ..AccessArgs::new(&req, &collection.slug)
        };
        execute_access(collection.access.create.as_ref(), access_args, false).await?;
    }

    let nothing = Arc::new(Document::new());
    let change = Change {
        req: req.clone(),
        collection: collection.clone(),
        id: None,
        original_doc: nothing.clone(),
        doc_with_locales: nothing,
        fields_to_validate: None,
        is_draft,
        override_access,
        override_lock: false,
    };
    let Changed { data, with_locales } = change.before(args.data).await?;

    let doc = if collection.auth.is_enabled() {
        register(&req, &collection, with_locales).await?
    } else {
        let create = db::Create {
            custom_id: collection.custom_id_type.and_then(|_| with_locales.id()),
            ..db::Create::new(collection.slug.as_str(), with_locales)
        };
        req.cms.db.create(&db_context(&req), create).await?
    };
    let options = ReadOptions {
        depth: args.depth,
        draft: args.draft,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select_for(&collection, HookOperation::Create, &req, args.select).map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
    };
    let doc = with_collection(&collection, doc);
    if collection.versions.is_enabled() {
        let id = doc
            .id()
            .ok_or_else(|| Error::internal("The database returned a document without an ID."))?;
        let version = SaveVersion {
            autosave: args.autosave,
            ..SaveVersion::new(id, doc.clone())
        };
        save_version(&req, &collection, version).await?;
    }
    if collection.auth.is_enabled()
        && !args.disable_verification_email
        && doc.text("email").is_some_and(|email| !email.is_empty())
        && let Some(token) = doc.text("_verificationToken")
    {
        send_verification_email(&req, &collection, &doc, token).await?;
    }
    let doc = change.after(data, doc, &options).await?;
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
