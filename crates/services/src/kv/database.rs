use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    AccessArgs, Collection, CollectionAccess, CollectionAdmin, Database, DocumentExt, Function,
    KvAdapter, KvStore, Result, Select, SyncFunction, Value, Where,
    db::{Count, DbContext, DeleteMany, DeleteOne, Find, FindOne, Upsert},
    document, field, json, text,
};

#[derive(Clone, Debug, Default)]
pub struct DatabaseKv {
    collection_overrides: Option<SyncFunction<Collection, Collection>>,
}

pub fn database_kv() -> DatabaseKv {
    DatabaseKv::default()
}

impl DatabaseKv {
    pub fn collection_overrides(
        mut self,
        change: impl Fn(Collection) -> Collection + Send + Sync + 'static,
    ) -> Self {
        self.collection_overrides = Some(SyncFunction::new(change));
        self
    }

    fn table(&self) -> Collection {
        let deny = || Some(Function::new(|_: AccessArgs| false));
        let collection = Collection::new("payload-kv")
            .access(CollectionAccess {
                create: deny(),
                delete: deny(),
                read: deny(),
                update: deny(),
                ..CollectionAccess::default()
            })
            .admin(CollectionAdmin::new().hidden(true))
            .authorship(false)
            .field(text("key").index().required().unique())
            .field(json("data").required())
            .lock_documents(false)
            .timestamps(false)
            .versions(false);
        match &self.collection_overrides {
            Some(change) => change.call(collection),
            None => collection,
        }
    }
}

#[async_trait]
impl KvAdapter for DatabaseKv {
    fn name(&self) -> &str {
        "database"
    }

    fn collection(&self) -> Option<Collection> {
        Some(self.table())
    }

    async fn connect(&self, db: Arc<dyn Database>) -> Result<Arc<dyn KvStore>> {
        let collection = self.table().slug;
        Ok(Arc::new(DatabaseStore { collection, db }))
    }
}

struct DatabaseStore {
    collection: String,
    db: Arc<dyn Database>,
}

fn by_key(key: &str) -> Where {
    field("key").equals(key)
}

#[async_trait]
impl KvStore for DatabaseStore {
    async fn get(&self, key: &str) -> Result<Option<Value>> {
        let find = FindOne::new(&*self.collection)
            .select(Select::include(["data", "key"]))
            .filter(by_key(key));
        let doc = self.db.find_one(&DbContext::default(), find).await?;
        Ok(doc.map(|mut doc| doc.shift_remove("data").unwrap_or_default()))
    }

    async fn set(&self, key: &str, value: Value) -> Result<()> {
        let data = document! { "data": value, "key": key };
        let upsert = Upsert::new(&*self.collection, data)
            .filter(by_key(key))
            .returning(false);
        self.db.upsert(&DbContext::default(), upsert).await?;
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<()> {
        let delete = DeleteOne::new(&*self.collection)
            .filter(by_key(key))
            .returning(false);
        self.db.delete_one(&DbContext::default(), delete).await?;
        Ok(())
    }

    async fn keys(&self) -> Result<Vec<String>> {
        let find = Find::new(&*self.collection)
            .limit(0)
            .pagination(false)
            .select(Select::include(["key"]));
        let page = self.db.find(&DbContext::default(), find).await?;
        let key = |doc: &cargohold_contracts::Document| doc.text("key").map(String::from);
        Ok(page.docs.iter().filter_map(key).collect())
    }

    async fn clear(&self) -> Result<()> {
        let delete = DeleteMany::new(&*self.collection);
        self.db.delete_many(&DbContext::default(), delete).await
    }

    async fn has(&self, key: &str) -> Result<bool> {
        let count = Count::new(&*self.collection).filter(by_key(key));
        let found = self.db.count(&DbContext::default(), count).await?;
        Ok(found.total_docs > 0)
    }
}
