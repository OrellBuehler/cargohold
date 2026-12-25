use std::sync::Arc;

use cargohold_auth::read_collection_version;
use cargohold_contracts::{
    Access, AccessArgs, AfterReadFields, Document, DocumentExt, EntityConfig, Error,
    FlattenedField, HookOperation, Id, Populate, ReadHookArgs, Req, Result, Select, SelectMode,
    Value, Where,
};
use cargohold_hooks::{join_all, run_hooks};
use cargohold_query::{
    append_version, collection_version_fields, exclude_trashed, resolve_select,
    resolve_virtual_fields,
};

use super::{
    Collection,
    files::{check_version_files, mark_file_urls},
};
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
    pub omits_parent: bool,
    pub override_access: bool,
    pub populate: Option<Populate>,
    pub query: Where,
    pub select: Option<Select>,
    pub show_hidden_fields: bool,
}

impl Output<'_> {
    pub async fn finish(self, mut versions: Vec<Document>) -> Result<Vec<Document>> {
        let has_files = self.collection.upload.is_enabled();
        if has_files && !self.override_access {
            check_version_files(self.req, self.collection, &versions).await?;
        }
        if self.omits_parent {
            for version in &mut versions {
                version.shift_remove("parent");
            }
        }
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
        for (version, mut doc) in versions.iter_mut().zip(docs) {
            if let Some(id) = version.id().filter(|_| has_files) {
                mark_file_urls(self.req, self.collection, &mut doc, &id);
            }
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

pub(super) fn select_parent(select: Option<Select>) -> (Option<Select>, bool) {
    let Some(mut select) = select else {
        return (None, false);
    };
    let parent = select.0.get("parent");
    let omits_parent = match select.mode() {
        SelectMode::Include => parent != Some(&Value::Bool(true)),
        SelectMode::Exclude => parent == Some(&Value::Bool(false)),
    };
    match select.mode() {
        SelectMode::Include => select.0.insert("parent".into(), true.into()),
        SelectMode::Exclude => select.0.shift_remove("parent"),
    };
    (Some(select), omits_parent)
}
