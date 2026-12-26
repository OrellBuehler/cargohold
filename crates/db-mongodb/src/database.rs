use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DistinctPage, Document as Data, Error, IdType, Page, Result, TotalDocs,
    TransactionId,
    db::{self, DbContext, Migrations},
};
use mongodb::{
    Client,
    bson::{Bson, doc},
    error::UNKNOWN_TRANSACTION_COMMIT_RESULT,
    options::TransactionOptions,
};
use tokio::sync::Mutex as AsyncMutex;

use crate::{
    access::{Access, Session, Storage},
    indexes::prepare,
    values::from_document,
};

const COMMIT_RETRY_TIME: Duration = Duration::from_secs(120);
const COMMIT_RETRY_DELAY: Duration = Duration::from_millis(5);
const LONGEST_COMMIT_RETRY_DELAY: Duration = Duration::from_millis(500);

pub(crate) struct MongoDatabase {
    pub client: Client,
    pub storage: Arc<Storage>,
    pub migrations: Migrations,
    pub transactions: Option<TransactionOptions>,
    pub sessions: Mutex<HashMap<TransactionId, Session>>,
    pub has_single_transaction: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MongoDatabase {
    fn access<'a>(&'a self, ctx: &'a DbContext) -> Access<'a> {
        let session = ctx.transaction.as_ref();
        let session = session.and_then(|id| lock(&self.sessions).get(id).cloned());
        Access {
            storage: &self.storage,
            session,
            i18n: &ctx.i18n,
        }
    }

    async fn commit(&self, session: Session) -> Result<()> {
        let mut session = session.lock().await;
        let deadline = Instant::now() + COMMIT_RETRY_TIME;
        let mut delay = COMMIT_RETRY_DELAY;
        loop {
            let Err(error) = session.commit_transaction().await else {
                return Ok(());
            };
            let is_unknown = error.contains_label(UNKNOWN_TRANSACTION_COMMIT_RESULT);
            if !is_unknown || Instant::now() + delay >= deadline {
                return Err(error.into());
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 3 / 2).min(LONGEST_COMMIT_RETRY_DELAY);
        }
    }
}

macro_rules! stored {
    ($($method:ident($args:ident) -> $output:ty = |$access:ident, $given:ident| $call:expr;)+) => {
        #[async_trait]
        impl Database for MongoDatabase {
            fn name(&self) -> &str {
                "mongoose"
            }

            fn default_id_type(&self) -> IdType {
                IdType::Text
            }

            fn allow_id_on_create(&self) -> bool {
                self.storage.behavior.allows_id_on_create
            }

            fn bulk_operations_single_transaction(&self) -> bool {
                self.has_single_transaction
            }

            fn migrations(&self) -> &Migrations {
                &self.migrations
            }

            async fn disconnect(&self) -> Result<()> {
                self.client.clone().shutdown().await;
                Ok(())
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                let Some(options) = &self.transactions else {
                    return Ok(None);
                };
                let mut session = self.client.start_session().await?;
                session.start_transaction().with_options(options.clone()).await?;
                let id = session.id().get("id").map(|id| match id {
                    Bson::Binary(id) => id.bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
                    id => id.to_string(),
                });
                let id = TransactionId::from(id.unwrap_or_default());
                lock(&self.sessions).insert(id.clone(), Arc::new(AsyncMutex::new(session)));
                Ok(Some(id))
            }

            async fn commit_transaction(&self, id: &TransactionId) -> Result<()> {
                let session = lock(&self.sessions).remove(id);
                match session {
                    Some(session) => self.commit(session).await,
                    None => Ok(()),
                }
            }

            async fn rollback_transaction(&self, id: &TransactionId) -> Result<()> {
                let session = lock(&self.sessions).remove(id);
                if let Some(session) = session {
                    let _ = session.lock().await.abort_transaction().await;
                }
                Ok(())
            }

            fn abandon_transaction(&self, id: &TransactionId) {
                lock(&self.sessions).remove(id);
            }

            $(async fn $method(&self, ctx: &DbContext, $given: db::$args) -> Result<$output> {
                let $access = self.access(ctx);
                $call
            })+

            async fn reset(&self, _ctx: &DbContext, _args: db::Reset) -> Result<()> {
                let database = &self.storage.database;
                for name in database.list_collection_names().await? {
                    if !name.starts_with("system.") {
                        let collection = database.collection::<mongodb::bson::Document>(&name);
                        collection.delete_many(doc! {}).await?;
                    }
                }
                Ok(())
            }

            async fn drop_database(&self, ctx: &DbContext, _args: db::DropDatabase) -> Result<()> {
                if self.storage.behavior.clears_instead_of_drop {
                    return self.reset(ctx, db::Reset).await;
                }
                self.storage.database.drop().await?;
                prepare(self.storage.clone()).await
            }

            async fn push_schema(&self, ctx: &DbContext, args: db::PushSchema) -> Result<db::PushedSchema> {
                if args.drop_database {
                    self.drop_database(ctx, db::DropDatabase).await?;
                }
                Ok(db::PushedSchema::default())
            }
        }
    };
}

stored! {
    create(Create) -> Data = |access, args| access.create(args).await;
    find(Find) -> Page = |access, args| access.find_documents(args).await;
    find_one(FindOne) -> Option<Data> = |access, args| access.find_one(args).await;
    find_distinct(FindDistinct) -> DistinctPage = |access, args| access.find_distinct(args).await;
    find_document_locks(Find) -> Page = |access, args| access.find_documents(args).await;
    query_drafts(Find) -> Page = |access, args| access.query_drafts(args).await;
    count(Count) -> TotalDocs = |access, args| {
        let model = access.storage.models.collection(&args.collection)?;
        access.count_matching(model, &args.filter, args.locale.as_deref()).await
    };
    update_one(UpdateOne) -> Option<Data> = |access, args| access.update_one(args).await;
    update_many(UpdateMany) -> Option<Vec<Data>> = |access, args| access.update_many(args).await;
    upsert(Upsert) -> Data = |access, args| access.upsert(args).await;
    delete_one(DeleteOne) -> Option<Data> = |access, args| access.delete_one(args).await;
    delete_many(DeleteMany) -> () = |access, args| {
        let model = access.storage.models.collection(&args.collection)?;
        access.delete_matching(model, &args.filter, None).await
    };
    copy(Copy) -> Data = |access, args| access.copy(args).await;
    batch(Batch) -> Vec<db::BatchResult> = |access, args| Ok(access.batch(args).await);
    create_version(CreateVersion) -> Data = |access, args| access.create_version(args).await;
    find_versions(Find) -> Page = |access, args| access.find_versions(args).await;
    count_versions(Count) -> TotalDocs = |access, args| {
        let model = access.storage.models.collection_versions(&args.collection)?;
        access.count_matching(model, &args.filter, args.locale.as_deref()).await
    };
    update_version(UpdateVersion) -> Option<Data> = |access, args| access.update_version(args).await;
    delete_versions(DeleteVersions) -> () = |access, args| {
        let model = access.storage.models.collection_versions(&args.collection)?;
        access.delete_matching(model, &args.filter, args.locale.as_deref()).await
    };
    find_global(FindGlobal) -> Option<Data> = |access, args| access.find_global(args).await;
    create_global(CreateGlobal) -> Data = |access, args| access.create_global(args).await;
    update_global(UpdateGlobal) -> Data = |access, args| access.update_global(args).await;
    create_global_version(CreateGlobalVersion) -> Data = |access, args| {
        access.create_global_version(args).await
    };
    find_global_versions(FindGlobalVersions) -> Page = |access, args| {
        access.find_global_versions(args).await
    };
    count_global_versions(CountGlobalVersions) -> TotalDocs = |access, args| {
        let model = access.storage.models.global_versions(&args.global)?;
        access.count_matching(model, &args.filter, args.locale.as_deref()).await
    };
    update_global_version(UpdateGlobalVersion) -> Option<Data> = |access, args| {
        access.update_global_version(args).await
    };
    delete_global_versions(DeleteGlobalVersions) -> () = |access, args| {
        let model = access.storage.models.global_versions(&args.global_slug)?;
        access.delete_matching(model, &args.filter, args.locale.as_deref()).await
    };
    update_jobs(UpdateJobs) -> Option<Vec<Data>> = |access, args| access.update_jobs(args).await;
    predefined_migration(PredefinedMigration) -> () = |access, args| {
        access.migrate_predefined(args).await
    };
    execute(Execute) -> Vec<Data> = |access, args| {
        let command = serde_json::from_str(&args.statement).map_err(|error| {
            Error::internal(format!("A MongoDB command is a JSON object: {error}"))
        })?;
        let answer = access.command(command).await?;
        let first = answer.get_document("cursor").and_then(|cursor| cursor.get_array("firstBatch"));
        Ok(match first {
            Ok(found) => {
                let found = found.iter().filter_map(Bson::as_document).cloned();
                found.map(from_document).collect()
            }
            Err(_) => vec![from_document(answer)],
        })
    };
}
