use std::sync::Arc;

use cargohold_contracts::{
    AfterChangeArgs, AfterChangeFields, BeforeChangeArgs, BeforeChangeFields, BeforeValidateArgs,
    BeforeValidateFields, Document, EntityConfig, FieldOperation, Id, Operation, Req, Result,
};
use cargohold_hooks::run_hooks;

use crate::{
    Collection,
    read::{ReadOptions, after_read},
};

pub(crate) struct Change {
    pub req: Req,
    pub collection: Collection,
    pub id: Option<Id>,
    pub original_doc: Arc<Document>,
    pub doc_with_locales: Arc<Document>,
    pub fields_to_validate: Option<Vec<String>>,
    pub override_access: bool,
    pub override_lock: bool,
}

pub(crate) struct Changed {
    pub data: Document,
    pub with_locales: Document,
}

impl Change {
    fn operations(&self) -> (Operation, FieldOperation) {
        match self.id {
            Some(_) => (Operation::Update, FieldOperation::Update),
            None => (Operation::Create, FieldOperation::Create),
        }
    }

    fn entity(&self) -> EntityConfig {
        EntityConfig::Collection(self.collection.clone())
    }

    pub async fn before(&self, data: Document) -> Result<Changed> {
        let (operation, field_operation) = self.operations();
        let fields = &self.req.cms.operations.fields;
        let hooks = &self.collection.hooks;
        let original = &self.original_doc;

        let data = fields
            .before_validate(
                self.req.clone(),
                BeforeValidateFields {
                    entity: self.entity(),
                    id: self.id.clone(),
                    data,
                    doc: Some(original.clone()),
                    doc_for_hooks: None,
                    draft: false,
                    operation: field_operation,
                    override_access: self.override_access,
                },
            )
            .await?
            .data;
        let data = run_hooks(&hooks.before_validate, data, |data| BeforeValidateArgs {
            data,
            original_doc: Some(original.clone()),
            operation,
            collection: self.collection.clone(),
            draft: false,
            req: self.req.clone(),
        })
        .await?;
        let data = run_hooks(&hooks.before_change, data, |data| BeforeChangeArgs {
            data,
            original_doc: Some(original.clone()),
            operation,
            collection: self.collection.clone(),
            draft: false,
            override_access: self.override_access,
            override_lock: self.override_lock,
            req: self.req.clone(),
        })
        .await?;

        let mut with_id = data.clone();
        if let Some(id) = &self.id {
            with_id.insert("id".into(), id.clone().into());
        }
        let with_locales = fields
            .before_change(
                self.req.clone(),
                BeforeChangeFields {
                    entity: self.entity(),
                    id: self.id.clone(),
                    data: with_id,
                    doc: original.clone(),
                    doc_with_locales: self.doc_with_locales.clone(),
                    draft: false,
                    fields_to_validate: self.fields_to_validate.clone(),
                    is_validation: false,
                    operation: field_operation,
                    override_access: self.override_access,
                    skip_hooks: false,
                    skip_validation: false,
                },
            )
            .await?
            .data;
        Ok(Changed { data, with_locales })
    }

    pub async fn after(
        &self,
        data: Document,
        doc: Document,
        options: &ReadOptions,
    ) -> Result<Document> {
        let (operation, field_operation) = self.operations();
        let data = Arc::new(data);
        let doc = after_read(&self.req, &self.collection, doc, options).await?;
        let doc = self
            .req
            .cms
            .operations
            .fields
            .after_change(
                self.req.clone(),
                AfterChangeFields {
                    entity: self.entity(),
                    data: data.clone(),
                    doc,
                    draft: false,
                    operation: field_operation,
                    previous_doc: self.original_doc.clone(),
                },
            )
            .await?;
        run_hooks(&self.collection.hooks.after_change, doc, |doc| {
            AfterChangeArgs {
                doc,
                data: data.clone(),
                previous_doc: Some(self.original_doc.clone()),
                operation,
                collection: self.collection.clone(),
                draft: false,
                override_access: self.override_access,
                select: options.select.clone(),
                req: self.req.clone(),
            }
        })
        .await
    }
}
