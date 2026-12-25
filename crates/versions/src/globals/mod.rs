mod find;
mod find_versions;
mod locks;
mod restore;
mod update;
mod validate;
mod versions;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    AfterReadFields, CountGlobalVersions, Document, Drafts, EntityConfig, FindGlobal,
    FindGlobalVersionById, FindGlobalVersions, GlobalOperations, GlobalReadHookArgs, HookOperation,
    Page, Req, RestoreGlobalVersion, Result, SanitizedGlobal, Select, TotalDocs, UpdateGlobal,
    ValidateGlobal, ValidationResult,
};
use cargohold_hooks::reject_write_in_validation;
use cargohold_query::{add_virtual_relations, is_selected, resolve_select};

use crate::{db_context, locale_of};

type Global = Arc<SanitizedGlobal>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Globals;

#[async_trait]
impl GlobalOperations for Globals {
    async fn find_global(&self, req: Req, args: FindGlobal) -> Result<Option<Document>> {
        find::find_global(req, args).await
    }

    async fn update_global(&self, req: Req, args: UpdateGlobal) -> Result<Document> {
        reject_write_in_validation(&req)?;
        if args.disable_transaction {
            return update::update_global(req, args).await;
        }
        req.transaction(|req| update::update_global(req, args))
            .await
    }

    async fn validate_global(&self, req: Req, args: ValidateGlobal) -> Result<ValidationResult> {
        validate::validate_global(req, args).await
    }

    async fn find_global_versions(&self, req: Req, args: FindGlobalVersions) -> Result<Page> {
        find_versions::find_versions(req, args).await
    }

    async fn find_global_version_by_id(
        &self,
        req: Req,
        args: FindGlobalVersionById,
    ) -> Result<Option<Document>> {
        find_versions::find_version_by_id(req, args).await
    }

    async fn count_global_versions(
        &self,
        req: Req,
        args: CountGlobalVersions,
    ) -> Result<TotalDocs> {
        find_versions::count_versions(req, args).await
    }

    async fn restore_global_version(
        &self,
        req: Req,
        args: RestoreGlobalVersion,
    ) -> Result<Document> {
        reject_write_in_validation(&req)?;
        req.transaction(|req| restore::restore_version(req, args))
            .await
    }
}

fn drafts(global: &Global) -> Option<&Drafts> {
    global.versions.get()?.drafts.get()
}

fn select_for(
    req: &Req,
    global: &Global,
    operation: HookOperation,
    select: Option<Select>,
) -> Option<Select> {
    let select = resolve_select(global.select.as_ref(), operation, req, select);
    add_virtual_relations(&global.flattened_fields, select)
}

fn drop_unselected_type(select: Option<&Select>, doc: &mut Document) {
    if let Some(select) = select
        && !is_selected(Some(select), select.mode(), "globalType")
    {
        doc.shift_remove("globalType");
    }
}

fn read_hook_args(
    req: &Req,
    global: &Global,
    override_access: bool,
    doc: Document,
) -> GlobalReadHookArgs {
    GlobalReadHookArgs {
        doc,
        query: None,
        find_many: false,
        global: global.clone(),
        override_access,
        req: req.clone(),
    }
}

fn read_fields(req: &Req, global: &Global, doc: Document) -> AfterReadFields {
    AfterReadFields {
        fallback_locale: req.fallback_locale.clone(),
        locale: req.locale.clone(),
        ..AfterReadFields::new(EntityConfig::Global(global.clone()), doc)
    }
}

async fn after_read(req: &Req, args: AfterReadFields) -> Result<Document> {
    let fields = &req.cms.operations.fields;
    fields.after_read(req.clone(), args).await
}
