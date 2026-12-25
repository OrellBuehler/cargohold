use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, Document, EntityConfig, Error, Find, HookOperation,
    OperationArgs, Page, PageInfo, ReadHookArgs, ReadOperations, Req, Result, Where,
    db::{self, DbContext},
    execute_access,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use cargohold_query::check_access;

#[derive(Clone, Copy, Debug, Default)]
pub struct Reads;

pub fn combine_queries(filter: Where, access: Access) -> Where {
    match access.filter() {
        Some(access) => filter.and(access),
        None => filter,
    }
}

fn reject_missing(args: &Find) -> Result<()> {
    for (is_used, what) in [
        (args.draft, "reading drafts"),
        (args.include_lock_status, "the lock status"),
        (args.joins.is_some(), "joins"),
        (args.populate.is_some(), "populate"),
        (args.select.is_some(), "select"),
        (args.trash, "trash"),
    ] {
        if is_used {
            return Err(Error::not_implemented(what));
        }
    }
    Ok(())
}

#[async_trait]
impl ReadOperations for Reads {
    async fn find(&self, req: Req, args: Find) -> Result<Page> {
        let collection = req.cms.collection(&args.collection)?.clone();
        let override_access = args.override_access;
        let args = before_operation(
            &req,
            &collection,
            HookOperation::Read,
            override_access,
            args,
        )
        .await?;
        reject_missing(&args)?;
        let operation_args = OperationArgs::from(args.clone());

        let mut access = Access::Allow;
        if !override_access {
            access = execute_access(
                collection.access.read.as_ref(),
                AccessArgs::new(&req, &collection.slug),
                args.disable_errors,
            )
            .await?;
            if access.is_denied() {
                return Ok(Page {
                    docs: Vec::new(),
                    info: PageInfo::unpaged(0, args.limit.unwrap_or(0), 1),
                });
            }
        }

        let uses_pages = args.pagination && args.limit != Some(0);
        let sort = args
            .sort
            .filter(|sort| !sort.is_empty())
            .or_else(|| collection.default_sort.clone());
        if !override_access {
            check_access(&collection.flattened_fields, &args.filter, sort.as_ref())?;
        }
        let filter = Arc::new(combine_queries(args.filter, access));
        let page = req
            .cms
            .db
            .find(
                &DbContext {
                    transaction: req.transaction.clone(),
                    i18n: req.i18n.clone(),
                },
                db::Find {
                    limit: Some(args.limit.unwrap_or(if uses_pages { 10 } else { 0 })),
                    page: Some(args.page.filter(|page| *page != 0).unwrap_or(1)),
                    pagination: args.pagination,
                    sort,
                    filter: Where::clone(&filter),
                    ..db::Find::new(collection.slug.as_str())
                },
            )
            .await?;

        let mut docs = Vec::with_capacity(page.docs.len());
        for mut doc in page.docs {
            if collection.auth.is_enabled() {
                doc.insert("collection".into(), collection.slug.as_str().into());
            }
            let hook_args = |doc: Document| ReadHookArgs {
                doc,
                query: Some(filter.clone()),
                find_many: false,
                collection: collection.clone(),
                override_access,
                req: req.clone(),
            };
            let doc = run_hooks(&collection.hooks.before_read, doc, hook_args).await?;
            let doc = req
                .cms
                .operations
                .fields
                .after_read(
                    req.clone(),
                    AfterReadFields {
                        current_depth: args.current_depth.unwrap_or(1),
                        depth: args.depth.unwrap_or(req.cms.config.default_depth),
                        find_many: true,
                        fallback_locale: req.fallback_locale.clone(),
                        locale: req.locale.clone(),
                        override_access,
                        show_hidden_fields: args.show_hidden_fields,
                        ..AfterReadFields::new(EntityConfig::Collection(collection.clone()), doc)
                    },
                )
                .await?;
            let doc = run_hooks(&collection.hooks.after_read, doc, |doc| ReadHookArgs {
                find_many: true,
                ..hook_args(doc)
            })
            .await?;
            docs.push(doc);
        }

        let page = Page {
            docs,
            info: page.info,
        };
        after_operation(
            &req,
            &collection,
            HookOperation::Read,
            override_access,
            &operation_args,
            page,
        )
        .await
    }
}
