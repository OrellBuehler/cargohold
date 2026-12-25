use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, AfterChangeFields, AfterReadFields, Document, EntityConfig, Error,
    FieldOperation, FindGlobal, GlobalAfterChangeArgs, HookOperation, Req, RestoreGlobalVersion,
    Result, Where, db, execute_access, now_iso,
};
use cargohold_hooks::{before_global_operation, run_hooks};

use super::{
    after_read, db_context,
    find::find_global,
    find_versions::readable_version,
    read_fields, read_hook_args,
    versions::{Save, read_stored, save},
};
use crate::restore::restored_statuses;

pub(super) async fn restore_version(req: Req, args: RestoreGlobalVersion) -> Result<Document> {
    let global = req.cms.global(&args.slug)?.clone();
    let override_access = args.override_access;
    let is_draft = args.draft;
    let operation = HookOperation::RestoreVersion;
    before_global_operation(&req, &global, operation, override_access, args.clone()).await?;

    let mut doc = readable_version(&req, &global, args.id, override_access).await?;
    if is_draft {
        doc.insert("_status".into(), "draft".into());
    }
    let mut filters = Vec::new();
    if !override_access {
        for status in restored_statuses(is_draft, doc.get("_status")) {
            let access_args = AccessArgs {
                data: Some(Arc::new(status)),
                ..AccessArgs::new(&req, &global.slug)
            };
            let rule = global.access.update.as_ref();
            if let Access::Where(filter) = execute_access(rule, access_args, false).await? {
                filters.push(filter);
            }
        }
    }
    let previous = FindGlobal {
        depth: args.depth,
        override_access: true,
        ..FindGlobal::new(global.slug.as_str())
    };
    let previous = find_global(req.clone(), previous).await?;
    let previous = Arc::new(previous.unwrap_or_default());

    req.context.set("isRestoringVersion", true);
    for filter in filters {
        if read_stored(&req, &global, None, filter).await?.is_empty() {
            return Err(Error::forbidden(&req.i18n));
        }
    }
    let ctx = db_context(&req);
    let db = &req.cms.db;
    let stored = read_stored(&req, &global, None, Where::default()).await?;
    if !stored.is_empty() || is_draft {
        doc.insert("updatedAt".into(), now_iso().into());
        if !is_draft {
            let update = db::UpdateGlobal {
                is_restoring_version: true,
                ..db::UpdateGlobal::new(global.slug.as_str(), doc)
            };
            doc = db.update_global(&ctx, update).await?;
        }
    } else {
        let create = db::CreateGlobal::new(global.slug.as_str(), doc);
        doc = db.create_global(&ctx, create).await?;
    }
    let version = Save {
        doc,
        autosave: false,
        draft: is_draft,
        is_restored: true,
        unpublish: false,
        select: None,
    };
    let mut doc = save(&req, &global, version).await?;
    doc.insert("globalType".into(), global.slug.as_str().into());

    let read = AfterReadFields {
        depth: args.depth.unwrap_or(req.cms.config.default_depth),
        override_access,
        populate: args.populate.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
        ..read_fields(&req, &global, doc)
    };
    let doc = after_read(&req, read).await?;
    let hook_args = |doc| read_hook_args(&req, &global, override_access, doc);
    let doc = run_hooks(&global.hooks.after_read, doc, hook_args).await?;
    let change = AfterChangeFields {
        entity: EntityConfig::Global(global.clone()),
        data: Arc::new(doc.clone()),
        doc,
        draft: is_draft,
        operation: FieldOperation::Update,
        previous_doc: previous.clone(),
    };
    let fields = &req.cms.operations.fields;
    let doc = fields.after_change(req.clone(), change).await?;
    run_hooks(&global.hooks.after_change, doc, |doc| {
        GlobalAfterChangeArgs {
            data: Arc::new(doc.clone()),
            doc,
            previous_doc: Some(previous.clone()),
            global: global.clone(),
            draft: is_draft,
            override_access,
            req: req.clone(),
        }
    })
    .await
}
