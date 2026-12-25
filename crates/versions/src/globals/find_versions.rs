use std::sync::Arc;

use cargohold_auth::read_global_versions;
use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, CountGlobalVersions, Document, Error,
    FindGlobalVersionById, FindGlobalVersions, FlattenedField, GlobalReadHookArgs, HookOperation,
    Id, Page, Req, Result, Select, TotalDocs, Value, Where, db, field,
};
use cargohold_hooks::{before_global_operation, join_all, run_hooks};
use cargohold_query::{
    Queried, QueryCheck, Scope, global_version_fields, resolve_select, resolve_virtual_fields,
};

use super::{Global, after_read, db_context, locale_of, read_fields, read_hook_args};
use crate::select::{select_in_version, with_virtual_relations};

struct Versioned<'a> {
    req: &'a Req,
    global: &'a Global,
    fields: Vec<FlattenedField>,
    override_access: bool,
}

impl<'a> Versioned<'a> {
    fn new(req: &'a Req, global: &'a Global, override_access: bool) -> Self {
        Self {
            req,
            global,
            fields: global_version_fields(&req.cms.config, global),
            override_access,
        }
    }

    async fn access(&self, id: Option<Id>, disable_errors: bool) -> Result<Access> {
        if self.override_access {
            return Ok(Access::Allow);
        }
        let args = AccessArgs {
            id,
            ..AccessArgs::new(self.req, &self.global.slug)
        };
        let access = read_global_versions(self.global, args).await?;
        if access.is_denied() && !disable_errors {
            return Err(Error::forbidden(&self.req.i18n));
        }
        Ok(access)
    }

    fn scope(&self) -> Scope<'_> {
        Scope::versions(Queried::Global(self.global), &self.fields)
    }

    fn resolve(&self, filter: Where) -> Where {
        resolve_virtual_fields(&self.req.cms.config, &self.fields, filter)
    }

    fn restrict(&self, filter: Where, access: Access) -> Where {
        match access.filter() {
            Some(access) => filter.and(self.resolve(access)),
            None => filter,
        }
    }

    fn select(&self, select: Option<Select>) -> Option<Select> {
        let config = self.global.select.as_ref();
        let select = resolve_select(config, HookOperation::Read, self.req, select);
        with_virtual_relations(&self.global.flattened_fields, select)
    }
}

fn take_content(global: &Global, version: &mut Document) -> Document {
    let mut doc = match version.get_mut("version").map(Value::take) {
        Some(Value::Object(doc)) => doc,
        _ => Document::new(),
    };
    doc.insert("globalType".into(), global.slug.as_str().into());
    doc
}

pub(super) async fn find_versions(req: Req, args: FindGlobalVersions) -> Result<Page> {
    let global = req.cms.global(&args.slug)?.clone();
    let override_access = args.override_access;
    if !global.versions.is_enabled() {
        return Err(Error::not_found(&req.i18n));
    }
    let versioned = Versioned::new(&req, &global, override_access);
    let access = versioned.access(None, false).await?;
    let scope = versioned.scope();
    let mut check = QueryCheck::new(&req, override_access);
    check.sort(scope, args.sort.as_ref()).await?;
    let filter = versioned.resolve(args.filter);
    let filter = check.filter(scope, filter).await?;
    let filter = versioned.restrict(filter, access);
    let select = versioned.select(args.select);

    let uses_pages = args.pagination && args.limit != Some(0);
    let query = db::FindGlobalVersions {
        limit: Some(args.limit.unwrap_or(if uses_pages { 10 } else { 0 })),
        locale: locale_of(&req),
        page: Some(args.page.filter(|page| *page != 0).unwrap_or(1)),
        pagination: args.pagination,
        select: select.clone(),
        sort: args.sort,
        filter: filter.clone(),
        ..db::FindGlobalVersions::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    let page = db.find_global_versions(&db_context(&req), query).await?;

    let read = AfterReadFields {
        depth: args.depth.unwrap_or(req.cms.config.default_depth),
        find_many: true,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, Document::new())
    };
    let query = Arc::new(filter);
    let mut versions = page.docs;
    let docs = versions
        .iter_mut()
        .map(|version| take_content(&global, version));
    let docs = join_all(docs.map(|doc| {
        let args = AfterReadFields {
            doc,
            ..read.clone()
        };
        Box::pin(after_read(&req, args)) as _
    }))
    .await?;
    let docs: Vec<Document> = join_all(docs.into_iter().map(|doc| {
        let hook_args = |doc| GlobalReadHookArgs {
            find_many: true,
            query: Some(query.clone()),
            ..read_hook_args(&req, &global, override_access, doc)
        };
        Box::pin(run_hooks(&global.hooks.after_read, doc, hook_args)) as _
    }))
    .await?;
    for (version, doc) in versions.iter_mut().zip(docs) {
        version.insert("version".into(), doc.into());
    }
    Ok(Page {
        docs: versions,
        info: page.info,
    })
}

pub(super) async fn count_versions(req: Req, args: CountGlobalVersions) -> Result<TotalDocs> {
    let global = req.cms.global(&args.global)?.clone();
    let override_access = args.override_access;
    let operation = HookOperation::CountVersions;
    before_global_operation(&req, &global, operation, override_access, args.clone()).await?;
    let versioned = Versioned::new(&req, &global, override_access);
    let access = versioned.access(None, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(TotalDocs { total_docs: 0 });
    }
    let filter = QueryCheck::new(&req, override_access)
        .filter(versioned.scope(), versioned.resolve(args.filter))
        .await?;
    let query = db::CountGlobalVersions {
        locale: locale_of(&req),
        filter: versioned.restrict(filter, access),
        ..db::CountGlobalVersions::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    db.count_global_versions(&db_context(&req), query).await
}

pub(super) async fn find_version_by_id(
    req: Req,
    args: FindGlobalVersionById,
) -> Result<Option<Document>> {
    let global = req.cms.global(&args.slug)?.clone();
    let FindGlobalVersionById {
        id,
        disable_errors,
        override_access,
        ..
    } = args;
    if !global.versions.is_enabled() {
        return if disable_errors {
            Ok(None)
        } else {
            Err(Error::not_found(&req.i18n))
        };
    }
    let versioned = Versioned::new(&req, &global, override_access);
    let access = versioned.access(Some(id.clone()), disable_errors).await?;
    if access.is_denied() {
        return Ok(None);
    }
    if matches!(&id, Id::Text(id) if id.is_empty()) {
        return Err(Error::not_found(&req.i18n));
    }
    let is_filtered = matches!(access, Access::Where(_));
    let filter = versioned.restrict(field("id").equals(id), access);
    let select = versioned.select(args.select);
    let query = db::FindGlobalVersions {
        limit: Some(1),
        locale: locale_of(&req),
        select: select.clone(),
        filter: filter.clone(),
        ..db::FindGlobalVersions::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    let page = db.find_global_versions(&db_context(&req), query).await?;
    let Some(mut version) = page.docs.into_iter().next() else {
        return match (disable_errors, is_filtered) {
            (true, _) => Ok(None),
            (false, true) => Err(Error::forbidden(&req.i18n)),
            (false, false) => Err(Error::not_found(&req.i18n)),
        };
    };

    let hooks = &global.hooks;
    let hook_args = |doc| read_hook_args(&req, &global, override_access, doc);
    let doc = take_content(&global, &mut version);
    let doc = run_hooks(&hooks.before_read, doc, hook_args).await?;
    let read = AfterReadFields {
        current_depth: args.current_depth.filter(|depth| *depth != 0).unwrap_or(1),
        depth: args.depth.unwrap_or(req.cms.config.default_depth),
        override_access,
        populate: args.populate.map(Arc::new),
        select: select_in_version(select.as_ref()).map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, doc)
    };
    let doc = after_read(&req, read).await?;
    let query = Arc::new(filter);
    let doc = run_hooks(&hooks.after_read, doc, |doc| GlobalReadHookArgs {
        query: Some(query.clone()),
        ..hook_args(doc)
    })
    .await?;
    version.insert("version".into(), doc.into());
    Ok(Some(version))
}

pub(super) async fn readable_version(
    req: &Req,
    global: &Global,
    id: Id,
    override_access: bool,
) -> Result<Document> {
    let versioned = Versioned::new(req, global, override_access);
    let access = versioned.access(None, false).await?;
    let missing = match access {
        Access::Where(_) => Error::forbidden(&req.i18n),
        Access::Allow | Access::Deny => Error::not_found(&req.i18n),
    };
    let query = db::FindGlobalVersions {
        limit: Some(1),
        filter: versioned.restrict(field("id").equals(id), access),
        ..db::FindGlobalVersions::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    let page = db.find_global_versions(&db_context(req), query).await?;
    let version = page.docs.into_iter().next();
    let mut version = version.ok_or(missing)?;
    Ok(take_content(global, &mut version))
}
