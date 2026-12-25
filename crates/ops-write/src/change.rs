use std::sync::Arc;

use cargohold_contracts::{
    AfterChangeArgs, AfterChangeFields, BeforeChangeArgs, BeforeChangeFields, BeforeValidateArgs,
    BeforeValidateFields, Document, Drafts, EntityConfig, FieldOperation, Id, Operation, Req,
    Result, ValidatedFields, Value,
};
use cargohold_hooks::run_hooks;
use cargohold_versions::with_status_of;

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
    pub is_draft: bool,
    pub override_access: bool,
    pub override_lock: bool,
    pub status_for_all: Option<&'static str>,
}

pub(crate) struct Changed {
    pub data: Document,
    pub original_doc: Arc<Document>,
    pub with_locales: Document,
    pub status: Status,
}

pub(crate) struct Status {
    pub applies_to_all: bool,
    pub is_allowed: bool,
    pub is_given: bool,
}

pub(crate) fn drafts(collection: &Collection) -> Option<&Drafts> {
    collection.versions.get()?.drafts.get()
}

pub(crate) fn validates_drafts(collection: &Collection) -> bool {
    drafts(collection).is_some_and(|drafts| drafts.validate)
}

fn has_status(data: &Document, status: Option<&str>) -> bool {
    status.is_some() && data.get("_status").and_then(Value::as_str) == status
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
        let requested = self.status_for_all;
        let all_statuses = with_status_of(&self.original_doc, &self.doc_with_locales);
        let all_statuses = all_statuses.filter(|_| requested.is_some()).map(Arc::new);
        let doc_for_hooks = all_statuses
            .clone()
            .filter(|_| has_status(&data, requested));

        let ValidatedFields { data, denied } = fields
            .before_validate(
                self.req.clone(),
                BeforeValidateFields {
                    entity: self.entity(),
                    id: self.id.clone(),
                    data,
                    doc: Some(self.original_doc.clone()),
                    doc_for_hooks,
                    draft: self.is_draft,
                    operation: field_operation,
                    override_access: self.override_access,
                },
            )
            .await?;
        let is_allowed = !denied.iter().any(|path| path == "_status");
        let original = all_statuses
            .filter(|_| is_allowed && has_status(&data, requested))
            .unwrap_or_else(|| self.original_doc.clone());
        let data = run_hooks(&hooks.before_validate, data, |data| BeforeValidateArgs {
            data,
            original_doc: Some(original.clone()),
            operation,
            collection: self.collection.clone(),
            draft: self.is_draft,
            req: self.req.clone(),
        })
        .await?;
        let data = run_hooks(&hooks.before_change, data, |data| BeforeChangeArgs {
            data,
            original_doc: Some(original.clone()),
            operation,
            collection: self.collection.clone(),
            draft: self.is_draft,
            override_access: self.override_access,
            override_lock: self.override_lock,
            req: self.req.clone(),
        })
        .await?;

        let mut with_id = data.clone();
        if let Some(id) = &self.id {
            with_id.insert("id".into(), id.clone().into());
        }
        let mut doc_with_locales = self.doc_with_locales.clone();
        if self.id.is_none() && !is_allowed {
            let doc = Arc::make_mut(&mut doc_with_locales);
            doc.insert("_status".into(), Document::new().into());
        }
        let changed = fields
            .before_change(
                self.req.clone(),
                BeforeChangeFields {
                    entity: self.entity(),
                    id: self.id.clone(),
                    data: with_id,
                    doc: original.clone(),
                    doc_with_locales,
                    draft: self.is_draft,
                    fields_to_validate: self.fields_to_validate.clone(),
                    is_validation: false,
                    operation: field_operation,
                    override_access: self.override_access,
                    skip_hooks: false,
                    skip_validation: self.is_draft && !validates_drafts(&self.collection),
                },
            )
            .await?;
        let with_locales = changed.data;
        let processed = changed.data_for_locale.as_ref().unwrap_or(&with_locales);
        let status = Status {
            applies_to_all: is_allowed
                && has_status(&data, requested)
                && has_status(processed, requested),
            is_allowed,
            is_given: processed.contains_key("_status"),
        };
        Ok(Changed {
            data,
            original_doc: original,
            with_locales,
            status,
        })
    }

    pub async fn after(
        &self,
        data: Document,
        doc: Document,
        options: &ReadOptions,
    ) -> Result<Document> {
        let (operation, field_operation) = self.operations();
        let data = Arc::new(data);
        let previous_doc = match self.id {
            Some(_) => self.original_doc.clone(),
            None => Arc::default(),
        };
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
                    draft: self.is_draft,
                    operation: field_operation,
                    previous_doc: previous_doc.clone(),
                },
            )
            .await?;
        run_hooks(&self.collection.hooks.after_change, doc, |doc| {
            AfterChangeArgs {
                doc,
                data: data.clone(),
                previous_doc: Some(previous_doc.clone()),
                operation,
                collection: self.collection.clone(),
                draft: self.is_draft,
                override_access: self.override_access,
                select: options.select.clone(),
                req: self.req.clone(),
            }
        })
        .await
    }
}
