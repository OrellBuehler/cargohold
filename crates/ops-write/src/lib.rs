mod cleanup;
mod create;
mod delete;
mod locks;
mod read;
mod users;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    BulkResult, Create, Delete, DeleteById, Document, Error, Req, Result, SanitizedCollection,
    WriteOperations, db::DbContext,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Writes;

#[async_trait]
impl WriteOperations for Writes {
    async fn create(&self, req: Req, args: Create) -> Result<Document> {
        let collection = req.cms.collection(&args.collection)?.clone();
        in_transaction(req, args.disable_transaction, |req| {
            create::create(req, collection, args)
        })
        .await
    }

    async fn delete(&self, req: Req, args: Delete) -> Result<BulkResult> {
        let collection = req.cms.collection(&args.collection)?.clone();
        delete::delete(req, collection, args).await
    }

    async fn delete_by_id(&self, req: Req, args: DeleteById) -> Result<Document> {
        let collection = req.cms.collection(&args.collection)?.clone();
        in_transaction(req, args.disable_transaction, |req| {
            delete::delete_by_id(req, collection, args)
        })
        .await
    }
}

async fn in_transaction<T, F: Future<Output = Result<T>>>(
    req: Req,
    is_disabled: bool,
    work: impl FnOnce(Req) -> F,
) -> Result<T> {
    if is_disabled {
        return work(req).await;
    }
    req.transaction(work).await
}

fn reject_missing(collection: &SanitizedCollection, options: &[(bool, &str)]) -> Result<()> {
    let upload = (collection.upload.is_enabled(), "writing uploads");
    for (is_used, what) in options.iter().copied().chain([upload]) {
        if is_used {
            return Err(Error::not_implemented(what));
        }
    }
    Ok(())
}

fn db_context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

type Collection = Arc<SanitizedCollection>;
