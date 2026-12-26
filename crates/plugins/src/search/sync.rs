use cargohold_contracts::{
    AfterChangeArgs, Create, Delete, DeleteById, Document, DocumentExt, Error, Find, FindById, Id,
    Locale, Operation, Req, RequestOptions, Result, UpdateById, Value, document, field, js_number,
};
use cargohold_js::Js;
use cargohold_local_api::LocalApi;

use super::{BeforeSyncArgs, Priority, Search, SkipSyncArgs};

const SYNCED: &str = "syncedDocsSet";

pub(super) struct Sync<'a> {
    pub search: &'a Search,
    pub req: &'a Req,
    pub collection: &'a str,
    pub doc: &'a Document,
    pub locale: Option<Locale>,
}

pub(super) async fn after_change(search: &Search, args: AfterChangeArgs) -> Result<()> {
    let sync = Sync {
        search,
        req: &args.req,
        collection: &args.collection.slug,
        doc: &args.doc,
        locale: args.req.locale.clone(),
    };
    sync.run(args.operation).await.map(|_| ())
}

impl Sync<'_> {
    pub(super) async fn is_skipped(&self) -> bool {
        let Some(skip) = &self.search.options.skip_sync else {
            return false;
        };
        let args = SkipSyncArgs {
            collection_slug: self.collection.into(),
            doc: self.doc.clone(),
            locale: self.locale.clone(),
            req: self.req.clone(),
        };
        skip.call(args).await.unwrap_or_else(|error| {
            tracing::error!(
                "Search plugin: Error executing skipSync. Proceeding with sync. {error}"
            );
            false
        })
    }

    pub(super) async fn run(&self, operation: Operation) -> Result<bool> {
        let Some(id) = self.doc.id() else {
            return Ok(true);
        };
        if self.is_skipped().await || !self.is_first(&id) {
            return Ok(true);
        }
        let slug = &self.search.slug;
        let mut data = document! { "doc": { "relationTo": self.collection, "value": id.clone() } };
        if let Some(title) = self.doc.get("title") {
            data.insert("title".into(), title.clone());
        }
        let data = self.with_changes(&id, data).await?;
        let priority = self.default_priority().await;
        let saved = match operation {
            Operation::Create if self.syncs_document() => self.create(data, priority).await,
            Operation::Update => {
                self.update(&id, data, priority).await;
                Ok(())
            }
            _ => Ok(()),
        };
        let is_saved = saved.is_ok();
        if let Err(error) = saved {
            tracing::error!(
                "Error syncing {slug} document related to {} with id: '{id}'. {error}",
                self.collection
            );
        }
        Ok(is_saved)
    }

    fn is_first(&self, id: &Id) -> bool {
        let mut key = format!("{}:{}:{id}", self.search.slug, self.collection);
        if self.req.cms.config.localization.is_some() {
            let locale = self.locale.as_ref().map_or("undefined", Locale::as_str);
            key = format!("{key}:{locale}");
        }
        let mut synced = self.req.context.get(SYNCED).to_object();
        let is_first = synced.insert(key, true.into()).is_none();
        self.req.context.set(SYNCED, synced);
        is_first
    }

    fn is_trashed(&self) -> bool {
        self.doc.get("deletedAt").is_truthy()
    }

    fn is_draft(&self) -> bool {
        self.doc.text("_status") == Some("draft")
    }

    fn syncs_document(&self) -> bool {
        self.search.options.sync_drafts || !self.is_draft()
    }

    fn request(&self) -> RequestOptions {
        RequestOptions {
            locale: self.locale.clone(),
            req: Some(self.req.clone()),
            ..RequestOptions::default()
        }
    }

    async fn with_changes(&self, id: &Id, data: Document) -> Result<Document> {
        let Some(before_sync) = &self.search.options.before_sync else {
            return Ok(data);
        };
        let cms = &self.req.cms;
        let original_doc = if cms.config.localization.is_some() {
            let find = FindById::new(self.collection, id)
                .override_access(true)
                .request(self.request())
                .trash(self.is_trashed());
            cms.find_by_id(find).await?.unwrap_or_default()
        } else {
            self.doc.clone()
        };
        let args = BeforeSyncArgs {
            collection_slug: self.collection.into(),
            original_doc,
            req: self.req.clone(),
            search_doc: data.clone(),
        };
        Ok(before_sync.call(args).await?.unwrap_or(data))
    }

    async fn default_priority(&self) -> Value {
        let own = &self.search.options.default_priorities;
        match own.get(self.collection) {
            Some(Priority::Number(priority)) => js_number(*priority),
            Some(Priority::Function(priority)) => priority
                .call(self.doc.clone())
                .await
                .unwrap_or_else(|error| {
                    tracing::error!(
                        "{error}. Error gathering default priority for {} documents related to {}",
                        self.search.slug,
                        self.collection
                    );
                    0.into()
                }),
            None => 0.into(),
        }
    }

    async fn create(&self, mut data: Document, priority: Value) -> Result<()> {
        data.insert("priority".into(), priority);
        let create = Create::new(self.search.slug.as_str(), data)
            .depth(0)
            .override_access(true)
            .request(self.request());
        self.req.cms.create(create).await.map(|_| ())
    }

    async fn update(&self, id: &Id, data: Document, priority: Value) {
        let of_doc = field("doc.relationTo")
            .equals(self.collection)
            .and(field("doc.value").equals(id.clone()));
        let find = Find::new(self.search.slug.as_str())
            .depth(0)
            .filter(of_doc)
            .override_access(true)
            .request(self.request());
        let found = match self.req.cms.find(find).await {
            Ok(page) => page.docs,
            Err(error) => return self.log("finding", error),
        };
        let mut found = found.into_iter();
        let first = found.next();
        let duplicates: Vec<Value> = found.filter_map(|mut doc| doc.shift_remove("id")).collect();
        if !duplicates.is_empty() {
            let delete = Delete::new(self.search.slug.as_str())
                .depth(0)
                .filter(field("id").is_in(duplicates))
                .override_access(true)
                .req(self.req);
            if let Err(error) = self.req.cms.delete(delete).await {
                self.log("deleting duplicative", error);
            }
        }
        let Some((first, search_id)) = first.and_then(|doc| doc.id().map(|id| (doc, id))) else {
            if self.syncs_document()
                && let Err(error) = self.create(data, priority).await
            {
                self.log("creating", error);
            }
            return;
        };
        if self.is_trashed() {
            return self.delete(search_id).await;
        }
        if self.syncs_document() {
            self.replace(search_id.clone(), &first, data, priority)
                .await;
        }
        let deletes_drafts = self.search.options.delete_drafts.unwrap_or(true);
        if !deletes_drafts || !self.is_draft() {
            return;
        }
        let published = Find::new(self.collection)
            .depth(0)
            .filter(
                field("_status")
                    .equals("published")
                    .and(field("id").equals(id.clone())),
            )
            .override_access(true)
            .request(self.request());
        match self.req.cms.find_one(published).await {
            Ok(Some(_)) => {}
            Ok(None) => self.delete(search_id).await,
            Err(error) => self.log("finding", error),
        }
    }

    async fn replace(&self, id: Id, stored: &Document, mut data: Document, priority: Value) {
        let own = stored.get("priority").filter(|own| own.is_truthy());
        data.insert("priority".into(), own.cloned().unwrap_or(priority));
        let update = UpdateById::new(self.search.slug.as_str(), id, data)
            .depth(0)
            .override_access(true)
            .request(self.request());
        if let Err(error) = self.req.cms.update_by_id(update).await {
            self.log("updating", error);
        }
    }

    async fn delete(&self, id: Id) {
        let delete = DeleteById::new(self.search.slug.as_str(), id)
            .depth(0)
            .override_access(true)
            .req(self.req);
        if let Err(error) = self.req.cms.delete_by_id(delete).await {
            self.log("deleting", error);
        }
    }

    fn log(&self, action: &str, error: Error) {
        tracing::error!("Error {action} {} document. {error}", self.search.slug);
    }
}
