use cargohold_contracts::{
    CountVersions, HookOperation, OperationArgs, Req, Result, TotalDocs, db,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::{Queried, QueryCheck, Scope};

use super::{Collection, query::Versioned};
use crate::{db_context, locale_of};

pub(super) async fn count_versions(
    req: Req,
    collection: Collection,
    args: CountVersions,
) -> Result<TotalDocs> {
    const OPERATION: HookOperation = HookOperation::CountVersions;
    let override_access = args.override_access;
    let args = before_operation(&req, &collection, OPERATION, override_access, args).await?;
    let operation_args = OperationArgs::from(args.clone());
    let override_access = args.override_access;

    let versioned = Versioned::new(&req, &collection, override_access);
    let access = versioned.access(None, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(TotalDocs { total_docs: 0 });
    }
    let scope = Scope::versions(Queried::Collection(&collection), &versioned.fields);
    let filter = QueryCheck::new(&req, override_access)
        .filter(scope, versioned.resolve(args.filter))
        .await?;
    let query = db::Count {
        locale: locale_of(&req),
        filter: versioned.restrict(filter, access),
        ..db::Count::new(collection.slug.as_str())
    };
    let total = req.cms.db.count_versions(&db_context(&req), query).await?;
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
