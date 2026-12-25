use std::sync::Arc;

use cargohold_auth::read_collection_version;
use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, Document, EntityConfig, Error, FlattenedField,
    HookOperation, Id, Populate, ReadHookArgs, Req, Result, Select, Value, Where,
};
use cargohold_hooks::{join_all, run_hooks};
use cargohold_query::{
    append_version, collection_version_fields, exclude_trashed, resolve_select,
    resolve_virtual_fields,
};

use super::Collection;
use crate::select::{select_in_version, with_virtual_relations};

pub(super) struct Versioned<'a> {
    pub req: &'a Req,
    pub collection: &'a Collection,
    pub fields: Vec<FlattenedField>,
    pub override_access: bool,
}

impl<'a> Versioned<'a> {
    pub fn new(req: &'a Req, collection: &'a Collection, override_access: bool) -> Self {
        Self {
            req,
            collection,
            fields: collection_version_fields(&req.cms.config, collection),
            override_access,
        }
    }

    pub async fn access(&self, disable_errors: bool) -> Result<Access> {
        self.access_to(None, None, disable_errors).await
    }

    pub async fn access_to(
        &self,
        id: Option<Id>,
        parent: Option<Id>,
        disable_errors: bool,
    ) -> Result<Access> {
        if self.override_access {
            return Ok(Access::Allow);
        }
        let args = AccessArgs {
            id,
            ..AccessArgs::new(self.req, &self.collection.slug)
        };
        let access = read_collection_version(self.collection, args, parent).await?;
        if access.is_denied() && !disable_errors {
            return Err(Error::forbidden(&self.req.i18n));
        }
        Ok(access)
    }

    pub fn resolve(&self, filter: Where) -> Where {
        resolve_virtual_fields(&self.req.cms.config, &self.fields, filter)
    }

    pub fn restrict(&self, filter: Where, access: Access) -> Where {
        match access.filter() {
            Some(access) => filter.and(self.resolve(access)),
            None => filter,
        }
    }

    pub fn without_trash(&self, filter: Where, trash: bool) -> Where {
        let is_kept = exclude_trashed(self.collection, trash, Where::default());
        filter.and(append_version(is_kept))
    }

    pub fn select(&self, select: Option<Select>) -> Option<Select> {
        let config = self.collection.select.as_ref();
        let select = resolve_select(config, HookOperation::Read, self.req, select);
        with_virtual_relations(&self.collection.flattened_fields, select)
    }
}

pub(super) struct Output<'a> {
    pub req: &'a Req,
    pub collection: &'a Collection,
    pub current_depth: Option<i64>,
    pub depth: Option<i64>,
    pub find_many: bool,
    pub override_access: bool,
    pub populate: Option<Populate>,
    pub query: Where,
    pub select: Option<Select>,
    pub show_hidden_fields: bool,
}

impl Output<'_> {
    pub async fn finish(self, mut versions: Vec<Document>) -> Result<Vec<Document>> {
        let query = Arc::new(self.query);
        let hook_args = |doc, find_many| ReadHookArgs {
            doc,
            query: Some(query.clone()),
            find_many,
            collection: self.collection.clone(),
            override_access: self.override_access,
            req: self.req.clone(),
        };
        let config = &self.req.cms.config;
        let read = AfterReadFields {
            current_depth: self.current_depth.filter(|depth| *depth != 0).unwrap_or(1),
            depth: self
                .depth
                .unwrap_or(config.default_depth)
                .min(config.max_depth),
            fallback_locale: self.req.fallback_locale.clone(),
            find_many: self.find_many,
            locale: self.req.locale.clone(),
            override_access: self.override_access,
            populate: self.populate.map(Arc::new),
            select: select_in_version(self.select.as_ref()).map(Arc::new),
            show_hidden_fields: self.show_hidden_fields,
            ..AfterReadFields::new(
                EntityConfig::Collection(self.collection.clone()),
                Document::new(),
            )
        };
        let hooks = &self.collection.hooks;
        let fields = &self.req.cms.operations.fields;

        let docs = versions.iter_mut().map(take_content);
        let docs = join_all(docs.map(|doc| {
            let args = |doc| hook_args(doc, false);
            Box::pin(run_hooks(&hooks.before_read, doc, args)) as _
        }))
        .await?;
        let docs = join_all(docs.into_iter().map(|doc| {
            let args = AfterReadFields {
                doc,
                ..read.clone()
            };
            fields.after_read(self.req.clone(), args)
        }))
        .await?;
        let docs: Vec<Document> = join_all(docs.into_iter().map(|doc| {
            let args = |doc| hook_args(doc, self.find_many);
            Box::pin(run_hooks(&hooks.after_read, doc, args)) as _
        }))
        .await?;
        for (version, doc) in versions.iter_mut().zip(docs) {
            version.insert("version".into(), doc.into());
        }
        Ok(versions)
    }
}

fn take_content(version: &mut Document) -> Document {
    match version.get_mut("version").map(Value::take) {
        Some(Value::Object(doc)) => doc,
        _ => Document::new(),
    }
}
