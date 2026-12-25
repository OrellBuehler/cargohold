use cargohold_contracts::{
    Error, FindVersions, HookOperation, OperationArgs, Page, Req, Result, db,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::{Queried, QueryCheck, Scope};

use super::{
    Collection,
    query::{Output, Versioned, select_parent},
};
use crate::{db_context, locale_of};

pub(super) async fn find_versions(
    req: Req,
    collection: Collection,
    args: FindVersions,
) -> Result<Page> {
    const OPERATION: HookOperation = HookOperation::FindVersions;
    let override_access = args.override_access;
    let args = before_operation(&req, &collection, OPERATION, override_access, args).await?;
    let operation_args = OperationArgs::from(args.clone());
    let override_access = args.override_access;
    if !collection.versions.is_enabled() {
        return Err(Error::not_found(&req.i18n));
    }

    let versioned = Versioned::new(&req, &collection, override_access);
    let access = versioned.access(false).await?;
    let scope = Scope::versions(Queried::Collection(&collection), &versioned.fields);
    let mut check = QueryCheck::new(&req, override_access);
    check.sort(scope, args.sort.as_ref()).await?;
    let filter = versioned.resolve(args.filter);
    let filter = check.filter(scope, filter).await?;
    let filter = versioned.restrict(filter, access);
    let filter = versioned.without_trash(filter, args.trash);
    let select = versioned.select(args.select);
    let (with_parent, omits_parent) = match collection.upload.is_enabled() && !override_access {
        true => select_parent(select.clone()),
        false => (select.clone(), false),
    };

    let uses_pages = args.pagination && args.limit != Some(0);
    let query = db::Find {
        limit: Some(args.limit.unwrap_or(if uses_pages { 10 } else { 0 })),
        locale: locale_of(&req),
        page: Some(args.page.filter(|page| *page != 0).unwrap_or(1)),
        pagination: args.pagination,
        select: with_parent,
        sort: args.sort,
        filter: filter.clone(),
        ..db::Find::new(collection.slug.as_str())
    };
    let page = req.cms.db.find_versions(&db_context(&req), query).await?;
    let output = Output {
        req: &req,
        collection: &collection,
        current_depth: None,
        depth: args.depth,
        find_many: true,
        omits_parent,
        override_access,
        populate: args.populate,
        query: filter,
        select,
        show_hidden_fields: args.show_hidden_fields,
    };
    let page = Page {
        docs: output.finish(page.docs).await?,
        info: page.info,
    };
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        page,
    )
    .await
}
