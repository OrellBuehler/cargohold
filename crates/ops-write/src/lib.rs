mod bulk;
mod change;
mod cleanup;
mod create;
mod delete;
mod duplicate;
mod locks;
mod read;
mod rename;
mod reorder;
mod rows;
mod unique;
mod update;
mod validate;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Access, AccessArgs, BulkResult, Create, Delete, DeleteById, Document, Duplicate, File,
    Function, Id, RenameFile, Req, Result, SanitizedCollection, Update, UpdateById, Validate,
    ValidationResult, Where, WriteOperations, db::DbContext, execute_access,
};
use cargohold_hooks::reject_write_in_validation;
use cargohold_http::remove_temp_files;
use cargohold_query::{QueryCheck, resolve_virtual_fields};

pub use reorder::reorder_endpoint;

#[derive(Clone, Copy, Debug, Default)]
pub struct Writes;

#[async_trait]
impl WriteOperations for Writes {
    async fn create(&self, req: Req, args: Create) -> Result<Document> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        let (given, file) = (req.clone(), args.file.clone());
        let result = in_transaction(req, args.disable_transaction, |req| {
            create::create(req, collection, args)
        })
        .await;
        remove_temp_files(&given, file.as_ref()).await;
        result
    }

    async fn duplicate(&self, req: Req, args: Duplicate) -> Result<Document> {
        let args = Create {
            autosave: args.autosave,
            depth: args.depth,
            disable_transaction: args.disable_transaction,
            draft: args.draft,
            duplicate_from_id: Some(args.id),
            override_access: args.override_access,
            populate: args.populate,
            select: args.select,
            selected_locales: args.selected_locales,
            show_hidden_fields: args.show_hidden_fields,
            ..Create::new(args.collection, args.data)
        };
        self.create(req, args).await
    }

    async fn update(&self, req: Req, args: Update) -> Result<BulkResult> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        let (given, file) = (req.clone(), args.file.clone());
        let result = update::update(req, collection, args).await;
        remove_temp_files(&given, file.as_ref()).await;
        result
    }

    async fn update_by_id(&self, req: Req, args: UpdateById) -> Result<Document> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        let (given, file) = (req.clone(), args.file.clone());
        let result = in_transaction(req, args.disable_transaction, |req| {
            update::update_by_id(req, collection, args)
        })
        .await;
        remove_temp_files(&given, file.as_ref()).await;
        result
    }

    async fn delete(&self, req: Req, args: Delete) -> Result<BulkResult> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        delete::delete(req, collection, args).await
    }

    async fn delete_by_id(&self, req: Req, args: DeleteById) -> Result<Document> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        in_transaction(req, args.disable_transaction, |req| {
            delete::delete_by_id(req, collection, args)
        })
        .await
    }

    async fn rename_file(&self, req: Req, args: RenameFile) -> Result<Document> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        in_transaction(req, args.disable_transaction, |req| {
            rename::rename_file(req, collection, args)
        })
        .await
    }

    async fn validate(&self, req: Req, args: Validate) -> Result<ValidationResult> {
        let collection = req.cms.collection(&args.collection)?.clone();
        validate::validate(req, collection, args).await
    }
}

async fn in_transaction<T, F: Future<Output = Result<T>>>(
    req: Req,
    is_disabled: bool,
    work: impl FnOnce(Req) -> F,
) -> Result<T> {
    if is_disabled {
        return req.without_transaction(work).await;
    }
    req.transaction(work).await
}

async fn access_filter(
    req: &Req,
    collection: &SanitizedCollection,
    rule: Option<&Function<AccessArgs, Access>>,
    id: Option<&Id>,
    data: Option<&Document>,
) -> Result<Option<Where>> {
    let args = AccessArgs {
        id: id.cloned(),
        data: data.cloned().map(Arc::new),
        ..AccessArgs::new(req, &collection.slug)
    };
    let access = execute_access(rule, args, false).await?.filter();
    let fields = &collection.flattened_fields;
    Ok(access.map(|filter| resolve_virtual_fields(&req.cms.config, fields, filter)))
}

async fn check_filter(
    req: &Req,
    collection: &Collection,
    filter: Where,
    override_access: bool,
) -> Result<Where> {
    let filter = resolve_virtual_fields(&req.cms.config, &collection.flattened_fields, filter);
    QueryCheck::new(req, override_access)
        .filter(collection, filter)
        .await
}

fn with_file(req: &Req, file: Option<&File>) -> Req {
    if file.is_none() && req.file.is_none() {
        return req.clone();
    }
    req.with(|parts| parts.file = file.cloned().map(Arc::new))
}

fn db_context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

type Collection = Arc<SanitizedCollection>;
