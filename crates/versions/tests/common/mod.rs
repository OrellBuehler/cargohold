use std::sync::{Arc, Mutex};

use cargohold::{
    Cms, CmsParts, Database, Document, Error, IdType, Page, Result, TotalDocs,
    db::{self, DbContext},
};

pub struct Watched {
    inner: Arc<dyn Database>,
    calls: Mutex<Vec<&'static str>>,
    failures: Mutex<Vec<(&'static str, &'static str)>>,
}

pub fn watch(cms: &Cms) -> (Cms, Arc<Watched>) {
    let watched = Arc::new(Watched {
        inner: cms.db.clone(),
        calls: Mutex::default(),
        failures: Mutex::default(),
    });
    let cms = Cms::new(CmsParts {
        config: cms.config.clone(),
        db: watched.clone(),
        email: cms.email.clone(),
        kv: cms.kv.clone(),
        operations: cms.operations.clone(),
    });
    (cms, watched)
}

impl Watched {
    pub fn fail(&self, call: &'static str, message: &'static str) {
        self.failures.lock().unwrap().push((call, message));
    }

    pub fn count(&self, call: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|name| **name == call).count()
    }

    pub fn clear(&self) {
        self.calls.lock().unwrap().clear();
    }

    fn note(&self, call: &'static str) -> Result<()> {
        self.calls.lock().unwrap().push(call);
        let mut failures = self.failures.lock().unwrap();
        match failures.iter().position(|(name, _)| *name == call) {
            Some(index) => Err(Error::internal(failures.remove(index).1)),
            None => Ok(()),
        }
    }
}

macro_rules! forward {
    ($($method:ident($args:ident) -> $output:ty;)+) => {
        #[async_trait::async_trait]
        impl Database for Watched {
            fn name(&self) -> &str {
                self.inner.name()
            }

            fn default_id_type(&self) -> IdType {
                self.inner.default_id_type()
            }

            $(async fn $method(&self, ctx: &DbContext, args: db::$args) -> Result<$output> {
                self.note(stringify!($method))?;
                self.inner.$method(ctx, args).await
            })+
        }
    };
}

forward! {
    create(Create) -> Document;
    find(Find) -> Page;
    find_one(FindOne) -> Option<Document>;
    find_document_locks(Find) -> Page;
    query_drafts(Find) -> Page;
    count(Count) -> TotalDocs;
    update_one(UpdateOne) -> Option<Document>;
    delete_one(DeleteOne) -> Option<Document>;
    delete_many(DeleteMany) -> ();
    create_version(CreateVersion) -> Document;
    find_versions(Find) -> Page;
    count_versions(Count) -> TotalDocs;
    update_version(UpdateVersion) -> Option<Document>;
    delete_versions(DeleteVersions) -> ();
    find_global(FindGlobal) -> Option<Document>;
    create_global(CreateGlobal) -> Document;
    update_global(UpdateGlobal) -> Document;
    create_global_version(CreateGlobalVersion) -> Document;
    find_global_versions(FindGlobalVersions) -> Page;
    update_global_version(UpdateGlobalVersion) -> Option<Document>;
    delete_global_versions(DeleteGlobalVersions) -> ();
}
