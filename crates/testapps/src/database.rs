use std::sync::Arc;

use async_trait::async_trait;
use cargohold::{DistinctPage, Document, DocumentExt, Page, Result, TotalDocs, db::*};

pub struct ChangedDatabase {
    pub inner: Arc<dyn Database>,
    pub allow_id_on_create: bool,
    pub bulk_operations_single_transaction: bool,
}

macro_rules! forward {
    ($($method:ident($args:ty) -> $output:ty;)+) => {
        #[async_trait]
        impl Database for ChangedDatabase {
            fn name(&self) -> &str {
                self.inner.name()
            }

            fn default_id_type(&self) -> IdType {
                self.inner.default_id_type()
            }

            fn allow_id_on_create(&self) -> bool {
                self.allow_id_on_create
            }

            fn bulk_operations_single_transaction(&self) -> bool {
                self.bulk_operations_single_transaction
            }

            fn migrations(&self) -> &Migrations {
                self.inner.migrations()
            }

            async fn has_migrations_table(&self, ctx: &DbContext) -> Result<bool> {
                self.inner.has_migrations_table(ctx).await
            }

            async fn disconnect(&self) -> Result<()> {
                self.inner.disconnect().await
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                self.inner.begin_transaction().await
            }

            async fn commit_transaction(&self, id: &TransactionId) -> Result<()> {
                self.inner.commit_transaction(id).await
            }

            async fn rollback_transaction(&self, id: &TransactionId) -> Result<()> {
                self.inner.rollback_transaction(id).await
            }

            fn abandon_transaction(&self, id: &TransactionId) {
                self.inner.abandon_transaction(id);
            }

            async fn create(&self, ctx: &DbContext, mut args: Create) -> Result<Document> {
                if self.allow_id_on_create && args.custom_id.is_none() {
                    args.custom_id = args.data.id();
                }
                self.inner.create(ctx, args).await
            }

            $(async fn $method(&self, ctx: &DbContext, args: $args) -> Result<$output> {
                self.inner.$method(ctx, args).await
            })+
        }
    };
}

forward! {
    find(Find) -> Page;
    find_one(FindOne) -> Option<Document>;
    find_distinct(FindDistinct) -> DistinctPage;
    find_document_locks(Find) -> Page;
    query_drafts(Find) -> Page;
    count(Count) -> TotalDocs;
    update_one(UpdateOne) -> Option<Document>;
    update_many(UpdateMany) -> Option<Vec<Document>>;
    upsert(Upsert) -> Document;
    delete_one(DeleteOne) -> Option<Document>;
    delete_many(DeleteMany) -> ();
    copy(Copy) -> Document;
    batch(Batch) -> Vec<BatchResult>;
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
    count_global_versions(CountGlobalVersions) -> TotalDocs;
    update_global_version(UpdateGlobalVersion) -> Option<Document>;
    delete_global_versions(DeleteGlobalVersions) -> ();
    update_jobs(UpdateJobs) -> Option<Vec<Document>>;
    execute(Execute) -> Vec<Document>;
    query(Query) -> QueryResult;
    execute_script(ExecuteScript) -> ();
    predefined_migration(PredefinedMigration) -> ();
    reset(Reset) -> ();
    drop_database(DropDatabase) -> ();
    push_schema(PushSchema) -> PushedSchema;
}
