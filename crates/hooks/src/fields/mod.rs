mod after_change;
mod after_read;
mod before_change;
mod before_duplicate;
mod before_validate;
mod nodes;
mod paths;
mod populate;
mod state;
pub(crate) mod values;

use async_trait::async_trait;
use cargohold_contracts::{
    AfterChangeFields, AfterReadFields, BeforeChangeFields, BeforeDuplicateFields,
    BeforeValidateFields, ChangedFields, Document, EntityConfig, Field, FieldAccessArgs,
    FieldHookArgs, FieldPipeline, Req, Result, RichTextArgs, ValidatedFields,
};

pub use after_read::populate_rich_text;
use paths::Paths;
use state::empty_ref;

#[derive(Clone, Copy, Debug, Default)]
pub struct Fields;

#[async_trait]
impl FieldPipeline for Fields {
    async fn before_duplicate(&self, req: Req, args: BeforeDuplicateFields) -> Result<Document> {
        before_duplicate::run(&req, args).await
    }

    async fn before_validate(
        &self,
        req: Req,
        args: BeforeValidateFields,
    ) -> Result<ValidatedFields> {
        before_validate::run(&req, args).await
    }

    async fn before_change(&self, req: Req, args: BeforeChangeFields) -> Result<ChangedFields> {
        before_change::run(&req, args).await
    }

    async fn after_change(&self, req: Req, args: AfterChangeFields) -> Result<Document> {
        after_change::run(&req, args).await
    }

    async fn after_read(&self, req: Req, args: AfterReadFields) -> Result<Document> {
        after_read::run(&req, args).await
    }
}

fn hook_args(
    req: &Req,
    entity: &EntityConfig,
    field: &Field,
    siblings: &[Field],
    paths: &Paths,
) -> FieldHookArgs {
    FieldHookArgs {
        value: None,
        req: req.clone(),
        field: field.clone(),
        sibling_fields: siblings.into(),
        entity: entity.clone(),
        operation: None,
        path: paths.segments(),
        schema_path: paths.schema_segments(),
        index_path: paths.index_segments(),
        data: None,
        sibling_data: empty_ref(),
        block_data: None,
        original_doc: None,
        sibling_doc_with_locales: None,
        previous_doc: None,
        previous_sibling_doc: None,
        previous_value: None,
        current_depth: None,
        depth: None,
        draft: false,
        find_many: false,
        override_access: false,
        show_hidden_fields: false,
    }
}

fn rich_text_args(req: &Req, entity: &EntityConfig, field: &Field, paths: &Paths) -> RichTextArgs {
    RichTextArgs {
        value: None,
        req: req.clone(),
        field: field.clone(),
        entity: entity.clone(),
        operation: None,
        path: paths.segments(),
        schema_path: paths.schema_segments(),
        index_path: paths.index_segments(),
        parent_is_localized: false,
        data: None,
        sibling_data: empty_ref(),
        original_doc: None,
        previous_value: None,
        value_with_locales: None,
        current_depth: 0,
        depth: 0,
        draft: false,
        duplicate: false,
        find_many: false,
        flatten_locales: false,
        locale: None,
        fallback_locale: None,
        populate: None,
        override_access: false,
        show_hidden_fields: false,
        skip_validation: false,
        trigger_hooks: true,
        field_label_path: String::new(),
    }
}

fn access_args(req: &Req, entity: &EntityConfig) -> FieldAccessArgs {
    FieldAccessArgs {
        req: req.clone(),
        entity: entity.clone(),
        id: None,
        data: None,
        doc: None,
        sibling_data: None,
        block_data: None,
    }
}
