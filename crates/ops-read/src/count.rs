use cargohold_contracts::{Count, HookOperation, OperationArgs, Req, Result, TotalDocs, db};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::QueryCheck;

use crate::{ReadScope, db_context, locale_of};

pub(crate) async fn count(req: Req, args: Count) -> Result<TotalDocs> {
    const OPERATION: HookOperation = HookOperation::Count;
    let collection = req.cms.collection(&args.collection)?.clone();
    let override_access = args.override_access;
    let args = before_operation(&req, &collection, OPERATION, override_access, args).await?;
    let operation_args = OperationArgs::from(args.clone());
    let override_access = args.override_access;
    let scope = ReadScope {
        req: &req,
        collection: &collection,
        override_access,
        trash: args.trash,
    };

    let access = scope.access(None, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(TotalDocs { total_docs: 0 });
    }
    let filter = QueryCheck::new(&req, override_access)
        .with_access(&collection, access.clone())
        .filter(&collection, scope.with_virtual_fields(args.filter))
        .await?;
    let query = db::Count {
        locale: locale_of(&req),
        filter: scope.restrict(filter, access),
        ..db::Count::new(collection.slug.as_str())
    };
    let total = req.cms.db.count(&db_context(&req), query).await?;
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        total,
    )
    .await
}
