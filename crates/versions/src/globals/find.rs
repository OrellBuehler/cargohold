use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, Document, EntityConfig, FindGlobal, HookOperation, Req,
    Result, SelectMode, db, execute_access,
};
use cargohold_hooks::{before_global_operation, run_hooks};
use cargohold_ops_read::{DraftOf, replace_with_draft};

use super::{
    after_read, db_context, drafts, drop_unselected_type, locale_of, locks::add_lock_status,
    read_fields, read_hook_args, select_for,
};

pub(super) async fn find_global(req: Req, args: FindGlobal) -> Result<Option<Document>> {
    let global = req.cms.global(&args.slug)?.clone();
    let override_access = args.override_access;
    let known = before_global_operation(
        &req,
        &global,
        HookOperation::Read,
        override_access,
        args.clone(),
    )
    .await?
    .data;

    let mut access = Access::Allow;
    if !override_access {
        let access_args = AccessArgs::new(&req, &global.slug);
        let rule = global.access.read.as_ref();
        access = execute_access(rule, access_args, args.disable_errors).await?;
    }
    if access.is_denied() {
        return Ok(None);
    }

    let select = select_for(&req, &global, HookOperation::Read, args.select);
    let reads_draft = args.draft && drafts(&global).is_some();
    let mut db_select = select.clone();
    if let Some(select) = &mut db_select
        && reads_draft
        && select.mode() == SelectMode::Include
    {
        for name in ["createdAt", "updatedAt"] {
            select.0.insert(name.into(), true.into());
        }
    }
    let query = db::FindGlobal {
        locale: locale_of(&req),
        select: db_select,
        filter: access.clone().filter().unwrap_or_default(),
        ..db::FindGlobal::new(global.slug.as_str())
    };
    let stored = req.cms.db.find_global(&db_context(&req), query).await?;
    let stored = stored.filter(|doc| !doc.is_empty());
    if stored.is_none() && known.is_none() && matches!(access, Access::Where(_)) {
        return Ok((!args.disable_errors).then(Document::new));
    }

    let mut doc = known.or(stored).unwrap_or_default();
    if args.include_lock_status {
        add_lock_status(&req, &global, &mut doc).await;
    }
    if reads_draft {
        let draft = DraftOf {
            entity: &EntityConfig::Global(global.clone()),
            doc: &doc,
            access: &access,
            version_id: None,
            select: select.as_ref(),
        };
        doc = replace_with_draft(&req, draft).await?;
    }

    let hook_args = |doc| read_hook_args(&req, &global, override_access, doc);
    doc = run_hooks(&global.hooks.before_read, doc, hook_args).await?;
    drop_unselected_type(select.as_ref(), &mut doc);
    let fields = AfterReadFields {
        depth: args.depth.unwrap_or(req.cms.config.default_depth),
        draft: args.draft,
        flatten_locales: args.flatten_locales,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, doc)
    };
    let doc = after_read(&req, fields).await?;
    let doc = run_hooks(&global.hooks.after_read, doc, hook_args).await?;
    Ok(Some(doc))
}
