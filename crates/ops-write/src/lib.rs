mod create;
mod delete;
mod users;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    BulkResult, Create, Delete, Document, Error, Req, Result, SanitizedCollection, WriteOperations,
    db::DbContext,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Writes;

#[async_trait]
impl WriteOperations for Writes {
    async fn create(&self, req: Req, args: Create) -> Result<Document> {
        let collection = req.cms.collection(&args.collection)?.clone();
        if args.disable_transaction {
            return create::create(req, collection, args).await;
        }
        req.transaction(|req| create::create(req, collection, args))
            .await
    }

    async fn delete(&self, req: Req, args: Delete) -> Result<BulkResult> {
        let collection = req.cms.collection(&args.collection)?.clone();
        delete::reject_disabled(&collection, args.override_access)?;
        if args.disable_transaction {
            return delete::delete(req, collection, args).await;
        }
        req.transaction(|req| delete::delete(req, collection, args))
            .await
    }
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
