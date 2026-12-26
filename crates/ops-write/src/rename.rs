use cargohold_contracts::{
    Document, Error, HookOperation, OperationArgs, RenameFile, Req, Result, Update, UpdateById,
    Value, db, document, field,
};
use cargohold_files::{Generated, RenamedFiles, rename_files};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_versions::latest_version;
use http::StatusCode;

use crate::{Collection, access_filter, db_context, update::update_document};

const OPERATION: HookOperation = HookOperation::UpdateById;

pub(crate) async fn rename_file(
    req: Req,
    collection: Collection,
    args: RenameFile,
) -> Result<Document> {
    let override_access = args.override_access;
    let data = document! { "filename": args.filename };
    let args = UpdateById {
        depth: args.depth,
        disable_transaction: args.disable_transaction,
        draft: args.draft,
        override_access,
        ..UpdateById::new(args.collection, args.id, data)
    };
    let args = before_operation(&req, &collection, OPERATION, override_access, args).await?;
    let operation_args = OperationArgs::from(args.clone());
    if !collection.upload.is_enabled() {
        return Err(Error::api(
            "This collection does not support file rename.",
            StatusCode::BAD_REQUEST,
        ));
    }

    let id = args.id;
    let mut missing = Error::not_found(&req.i18n);
    let mut filter = field("id").equals(id.clone());
    if !override_access {
        let rule = collection.access.update.as_ref();
        let access = access_filter(&req, &collection, rule, Some(&id), Some(&args.data)).await?;
        if let Some(access) = access {
            missing = Error::forbidden(&req.i18n);
            filter = filter.and(access);
        }
    }
    let find = db::FindOne {
        locale: Some("all".into()),
        filter,
        ..db::FindOne::new(collection.slug.as_str())
    };
    let current = match args.draft {
        true => latest_version(&req, &collection, &id, find).await?,
        false => req.cms.db.find_one(&db_context(&req), find).await?,
    };
    let Some(current) = current else {
        return Err(missing);
    };

    let filename = args.data.get("filename").and_then(Value::as_str);
    let filename = filename.unwrap_or_default();
    let RenamedFiles { data, stored } =
        rename_files(&req, &collection, &id, current, filename).await?;
    let renamed = Generated {
        req: req.clone(),
        data,
        files: Vec::new(),
        is_rename: true,
    };
    let options = Update {
        depth: args.depth.or(Some(0)),
        draft: args.draft,
        override_access,
        override_lock: false,
        ..Update::new(args.collection, Document::new())
    };
    let doc = update_document(id, &collection, stored, renamed, &options, options.depth).await?;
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
