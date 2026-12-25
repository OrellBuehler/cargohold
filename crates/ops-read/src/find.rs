use std::sync::Arc;

use cargohold_contracts::{
    Find, HookOperation, OperationArgs, Page, PageInfo, Req, Result, SanitizedCollection, db,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::{QueryCheck, append_version, draft_select, draft_sort, select_for, sort_for};

use crate::{
    ReadScope, db_context, locale_of,
    locks::add_lock_status,
    output::{Output, name_collection},
};

pub(crate) fn has_drafts(collection: &SanitizedCollection) -> bool {
    let versions = collection.versions.get();
    versions.is_some_and(|versions| versions.drafts.is_enabled())
}

pub(crate) async fn find(req: Req, args: Find) -> Result<Page> {
    const OPERATION: HookOperation = HookOperation::Find;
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

    let select = select_for(&collection, HookOperation::Read, &req, args.select);
    let access = scope.access(None, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(Page {
            docs: Vec::new(),
            info: PageInfo::unpaged(0, args.limit.unwrap_or(0), 1),
        });
    }

    let mut check = QueryCheck::new(&req, override_access).with_access(&collection, access.clone());
    let filter = scope.with_virtual_fields(args.filter);
    let filter = check.filter(&collection, filter).await?;
    let mut filter = scope.restrict(filter, access);
    let mut sort = sort_for(&collection, args.sort);
    check.sort(&collection, sort.as_ref()).await?;
    let joins = scope.joins(args.joins).await?;

    let uses_pages = args.pagination && args.limit != Some(0);
    let limit = args.limit.unwrap_or(if uses_pages { 10 } else { 0 });
    let reads_drafts = args.draft && has_drafts(&collection);
    if reads_drafts {
        filter = append_version(filter);
        sort = Some(draft_sort(sort.as_ref()));
    }
    let filter = Arc::new(filter);
    let query = db::Find {
        joins,
        limit: Some(limit),
        locale: locale_of(&req),
        page: Some(args.page.filter(|page| *page != 0).unwrap_or(1)),
        sort,
        filter: filter.as_ref().clone(),
        ..db::Find::new(collection.slug.as_str())
    };
    let context = db_context(&req);
    let page = if reads_drafts {
        let query = db::Find {
            pagination: uses_pages,
            select: draft_select(select.clone()),
            ..query
        };
        req.cms.db.query_drafts(&context, query).await?
    } else {
        let query = db::Find {
            drafts_enabled: args.draft,
            pagination: args.pagination,
            select: select.clone(),
            ..query
        };
        req.cms.db.find(&context, query).await?
    };

    let mut docs = page.docs;
    name_collection(&collection, &mut docs);
    if args.include_lock_status {
        add_lock_status(&req, &collection, &mut docs, limit).await;
    }
    let output = Output {
        req: &req,
        collection: &collection,
        current_depth: args.current_depth,
        depth: args.depth,
        draft: args.draft,
        find_many: true,
        flatten_locales: true,
        override_access,
        populate: args.populate.map(Arc::new),
        query: filter,
        select: select.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
    };
    let page = Page {
        docs: output.finish(docs).await?,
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
