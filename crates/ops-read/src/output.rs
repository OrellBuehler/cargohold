use std::sync::Arc;

use cargohold_contracts::{
    AfterReadFields, BoxFuture, Document, EntityConfig, Populate, ReadHookArgs, Req, Result,
    SanitizedCollection, Select, Where,
};
use cargohold_hooks::{join_all, run_hooks};

async fn for_all<'a>(
    docs: Vec<Document>,
    work: impl Fn(Document) -> BoxFuture<'a, Result<Document>>,
) -> Result<Vec<Document>> {
    join_all(docs.into_iter().map(work)).await
}

pub(crate) struct Output<'a> {
    pub req: &'a Req,
    pub collection: &'a Arc<SanitizedCollection>,
    pub current_depth: Option<i64>,
    pub depth: Option<i64>,
    pub draft: bool,
    pub find_many: bool,
    pub flatten_locales: bool,
    pub override_access: bool,
    pub populate: Option<Arc<Populate>>,
    pub query: Arc<Where>,
    pub select: Option<Arc<Select>>,
    pub show_hidden_fields: bool,
}

impl Output<'_> {
    pub async fn finish(&self, docs: Vec<Document>) -> Result<Vec<Document>> {
        let hooks = &self.collection.hooks;
        let docs = for_all(docs, |doc| {
            Box::pin(run_hooks(&hooks.before_read, doc, |doc| {
                self.hook_args(doc, false)
            }))
        })
        .await?;
        let docs = for_all(docs, |doc| Box::pin(self.read_fields(doc))).await?;
        for_all(docs, |doc| {
            Box::pin(run_hooks(&hooks.after_read, doc, |doc| {
                self.hook_args(doc, self.find_many)
            }))
        })
        .await
    }

    async fn read_fields(&self, doc: Document) -> Result<Document> {
        let config = &self.req.cms.config;
        let entity = EntityConfig::Collection(self.collection.clone());
        let args = AfterReadFields {
            current_depth: self.current_depth.filter(|depth| *depth != 0).unwrap_or(1),
            depth: self
                .depth
                .unwrap_or(config.default_depth)
                .min(config.max_depth),
            draft: self.draft,
            fallback_locale: self.req.fallback_locale.clone(),
            find_many: self.find_many,
            flatten_locales: self.flatten_locales,
            locale: self.req.locale.clone(),
            override_access: self.override_access,
            populate: self.populate.clone(),
            select: self.select.clone(),
            show_hidden_fields: self.show_hidden_fields,
            ..AfterReadFields::new(entity, doc)
        };
        let fields = &self.req.cms.operations.fields;
        fields.after_read(self.req.clone(), args).await
    }

    fn hook_args(&self, doc: Document, find_many: bool) -> ReadHookArgs {
        ReadHookArgs {
            doc,
            query: Some(self.query.clone()),
            find_many,
            collection: self.collection.clone(),
            override_access: self.override_access,
            req: self.req.clone(),
        }
    }
}

pub(crate) fn name_collection(collection: &SanitizedCollection, docs: &mut [Document]) {
    if collection.auth.is_enabled() {
        for doc in docs {
            doc.insert("collection".into(), collection.slug.as_str().into());
        }
    }
}
