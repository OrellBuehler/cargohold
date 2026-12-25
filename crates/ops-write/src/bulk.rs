use cargohold_contracts::{
    BulkError, BulkResult, Error, HookOperation, Id, OperationArgs, Req, Result, db, field,
};
use cargohold_hooks::after_operation;

use crate::{Collection, db_context, in_transaction};

pub(crate) struct Bulk {
    pub args: OperationArgs,
    pub result: BulkResult,
    pub failure: Option<Error>,
}

pub(crate) async fn run_bulk<F: Future<Output = Result<Bulk>>>(
    req: Req,
    collection: &Collection,
    operation: HookOperation,
    override_access: bool,
    disable_transaction: bool,
    work: impl FnOnce(Req) -> F,
) -> Result<BulkResult> {
    let finish = async |req: &Req, args: &OperationArgs, result: BulkResult| {
        after_operation(req, collection, operation, override_access, args, result).await
    };
    let no_transaction = disable_transaction || req.cms.db.bulk_operations_single_transaction();
    let mut failed = None;
    let result = in_transaction(req.clone(), no_transaction, async |req| {
        let bulk = work(req.clone()).await?;
        match bulk.failure {
            None => finish(&req, &bulk.args, bulk.result).await,
            Some(error) => {
                failed = Some((bulk.args, bulk.result));
                Err(error)
            }
        }
    })
    .await;
    match failed {
        Some((args, result)) => finish(&req, &args, result).await,
        None => result,
    }
}

pub(crate) fn bulk_error(req: &Req, id: Id, error: &Error) -> BulkError {
    BulkError {
        id,
        is_public: req.cms.config.debug || error.is_public,
        message: error.message.clone(),
    }
}

pub(crate) async fn lost_transaction(
    req: &Req,
    collection: &Collection,
    result: &BulkResult,
) -> Option<Error> {
    req.transaction.as_ref()?;
    let id = result.errors.first()?.id.clone();
    let probe = db::Count::new(collection.slug.as_str()).filter(field("id").equals(id));
    req.cms.db.count(&db_context(req), probe).await.err()
}
