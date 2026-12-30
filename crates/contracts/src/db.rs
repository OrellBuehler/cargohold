use std::{
    fmt,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    DistinctPage, Document, Error, Function, I18n, Id, IntoFunction, Joins, Outcome, Page, Result,
    SanitizedConfig, Select, Sort, TotalDocs, Value, Where, macros::model,
};

#[derive(Clone, Debug)]
pub struct TransactionId {
    id: Arc<str>,
    state: Arc<Mutex<TransactionState>>,
}

#[derive(Debug, Default)]
pub(crate) struct TransactionState {
    pub is_owned: bool,
    pub end: Option<Outcome>,
}

impl TransactionId {
    pub fn as_str(&self) -> &str {
        &self.id
    }

    pub fn is_open(&self) -> bool {
        self.state().end.is_none()
    }

    pub fn is_lost(&self) -> bool {
        let state = self.state();
        state.is_owned && state.end.is_some_and(|end| end != Outcome::Saved)
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, TransactionState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PartialEq for TransactionId {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for TransactionId {}

impl Hash for TransactionId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl From<String> for TransactionId {
    fn from(id: String) -> Self {
        id.as_str().into()
    }
}

impl From<&str> for TransactionId {
    fn from(id: &str) -> Self {
        Self {
            id: id.into(),
            state: Arc::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DbContext {
    pub transaction: Option<TransactionId>,
    pub i18n: I18n,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdType {
    #[default]
    Number,
    Text,
}

#[async_trait]
pub trait DatabaseAdapter: Send + Sync + fmt::Debug {
    fn name(&self) -> &str;
    fn default_id_type(&self) -> IdType;
    fn allow_id_on_create(&self) -> bool;

    async fn create_migration(
        &self,
        _config: Arc<SanitizedConfig>,
        _args: CreateMigration,
    ) -> Result<CreatedMigration> {
        Err(Error::not_implemented("creating a migration"))
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolStatus {
    pub idle: usize,
    pub max: usize,
    pub used: usize,
}

macro_rules! database {
    ($($method:ident($args:ty) -> $output:ty;)+) => {
        #[async_trait]
        pub trait Database: Send + Sync {
            fn name(&self) -> &str;
            fn default_id_type(&self) -> IdType;

            fn allow_id_on_create(&self) -> bool {
                false
            }

            fn bulk_operations_single_transaction(&self) -> bool {
                false
            }

            fn migrations(&self) -> &Migrations {
                &NO_MIGRATIONS
            }

            async fn has_migrations_table(&self, _ctx: &DbContext) -> Result<bool> {
                Ok(true)
            }

            async fn disconnect(&self) -> Result<()> {
                Ok(())
            }

            fn pool(&self) -> Option<PoolStatus> {
                None
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                Ok(None)
            }

            async fn commit_transaction(&self, _id: &TransactionId) -> Result<()> {
                Ok(())
            }

            async fn rollback_transaction(&self, _id: &TransactionId) -> Result<()> {
                Ok(())
            }

            fn abandon_transaction(&self, _id: &TransactionId) {}

            $(async fn $method(&self, ctx: &DbContext, args: $args) -> Result<$output> {
                let _ = (ctx, args);
                Err(Error::not_implemented(concat!("database method ", stringify!($method))))
            })+
        }
    };
}

database! {
    create(Create) -> Document;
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

macro_rules! args {
    ($(pub struct $name:ident($($req:ident: $req_ty:ty),+) { $($body:tt)* })+) => {
        $(model! {
            #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
            pub struct $name($($req: $req_ty),+) { $($body)* }
        })+
    };
}

args! {
    pub struct Create(collection: String, data: Document) {
        #[serde(rename = "customID")]
        custom_id: Option<Id>,
        draft: bool,
        locale: Option<String>,
        returning: bool = true,
        select: Option<Select>,
    }

    pub struct Find(collection: String) {
        drafts_enabled: bool,
        joins: Option<Joins>,
        limit: Option<i64>,
        locale: Option<String>,
        page: Option<i64>,
        pagination: bool = true,
        select: Option<Select>,
        skip: Option<i64>,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindOne(collection: String) {
        drafts_enabled: bool,
        joins: Option<Joins>,
        locale: Option<String>,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindDistinct(collection: String, field: String) {
        limit: Option<i64>,
        locale: Option<String>,
        page: Option<i64>,
        related_access: Option<RelatedAccess>,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Count(collection: String) {
        locale: Option<String>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct UpdateOne(collection: String, data: Document) {
        id: Option<Id>,
        draft: bool,
        is_restoring_version: bool,
        joins: Option<Joins>,
        locale: Option<String>,
        options: Document,
        returning: bool = true,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct UpdateMany(collection: String, data: Document) {
        draft: bool,
        joins: Option<Joins>,
        limit: Option<i64>,
        locale: Option<String>,
        options: Document,
        returning: bool = true,
        select: Option<Select>,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Upsert(collection: String, data: Document) {
        joins: Option<Joins>,
        locale: Option<String>,
        returning: bool = true,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct DeleteOne(collection: String) {
        joins: Option<Joins>,
        returning: bool = true,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct DeleteMany(collection: String) {
        joins: Option<Joins>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Copy(collection: String) {
        data: Document,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct CreateVersion(collection_slug: String, parent: Id, version_data: Document) {
        autosave: bool,
        created_at: String,
        published_locale: Option<String>,
        returning: bool = true,
        select: Option<Select>,
        snapshot: bool,
        updated_at: String,
    }

    pub struct UpdateVersion(collection: String, version_data: Document) {
        id: Option<Id>,
        locale: Option<String>,
        options: Document,
        returning: bool = true,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct DeleteVersions(collection: String) {
        locale: Option<String>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct FindGlobal(slug: String) {
        locale: Option<String>,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct CreateGlobal(slug: String, data: Document) {
        returning: bool = true,
    }

    pub struct UpdateGlobal(slug: String, data: Document) {
        is_restoring_version: bool,
        options: Document,
        returning: bool = true,
        select: Option<Select>,
    }

    pub struct CreateGlobalVersion(global_slug: String, version_data: Document) {
        autosave: bool,
        created_at: String,
        published_locale: Option<String>,
        returning: bool = true,
        select: Option<Select>,
        snapshot: bool,
        updated_at: String,
    }

    pub struct FindGlobalVersions(global: String) {
        limit: Option<i64>,
        locale: Option<String>,
        page: Option<i64>,
        pagination: bool = true,
        select: Option<Select>,
        skip: Option<i64>,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct CountGlobalVersions(global: String) {
        locale: Option<String>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct UpdateGlobalVersion(global: String, version_data: Document) {
        id: Option<Id>,
        locale: Option<String>,
        options: Document,
        returning: bool = true,
        select: Option<Select>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct DeleteGlobalVersions(global_slug: String) {
        locale: Option<String>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct UpdateJobs(data: Document) {
        id: Option<Id>,
        limit: Option<i64>,
        returning: bool = true,
        sort: Option<Sort>,
        #[serde(rename = "where")]
        filter: Where,
    }

    pub struct Batch(operations: Vec<BatchOperation>) {
        batch_size: Option<i64>,
        should_continue_on_error: bool,
    }

    pub struct Execute(statement: String) {
        params: Vec<Value>,
    }

    pub struct Query(statement: String) {
        params: Vec<Value>,
    }

    pub struct ExecuteScript(sql: String) {}
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QueryResult {
    pub rows: Vec<Document>,
    pub row_count: u64,
}

pub type RelatedAccess = indexmap::IndexMap<String, Where>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reset;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropDatabase;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PredefinedMigration {
    BlocksAsJson { before: String, after: String },
    LocalizeStatus,
    RelationshipsV2V3,
    RowIds { plan: String },
    SizesToVariants,
    VariantsToSizes,
    VersionsV1V2,
}

pub trait Prompt: Send + Sync + fmt::Debug {
    fn confirm(&self, question: &str) -> Result<bool>;
    fn choose(&self, question: &str, answers: &[String]) -> Result<usize>;
}

#[derive(Clone, Debug, Default)]
pub struct PushSchema {
    pub drop_database: bool,
    pub force_accept_warning: bool,
    pub prompt: Option<Arc<dyn Prompt>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushedSchema {
    pub cancelled: bool,
    pub statements: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CreateMigration {
    pub migration_name: Option<String>,
    pub file: Option<String>,
    pub force_accept_warning: bool,
    pub skip_empty: bool,
    pub prompt: Option<Arc<dyn Prompt>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", content = "args", rename_all = "camelCase")]
pub enum BatchOperation {
    Create(Create),
    DeleteOne(DeleteOne),
    UpdateOne(UpdateOne),
}

#[derive(Debug)]
pub enum BatchResult {
    Succeeded { id: Id, document: Option<Document> },
    Failed(Error),
    NoMatch,
    Unattempted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedMigration {
    pub created: bool,
    pub path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    pub migrated: Vec<String>,
    pub rolled_back: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStatus {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<i64>,
    pub name: String,
    pub ran: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Migrate {
    pub force_accept_warning: bool,
    pub prompt: Option<Arc<dyn Prompt>>,
}

#[derive(Clone, Debug)]
pub struct Migrations {
    pub list: Vec<Migration>,
    pub run_on_start: bool,
    pub push_in_development: bool,
}

static NO_MIGRATIONS: Migrations = Migrations {
    list: Vec::new(),
    run_on_start: false,
    push_in_development: false,
};

#[derive(Clone, Debug)]
pub struct Migration {
    pub name: String,
    pub up: Function<crate::Req, ()>,
    pub down: Function<crate::Req, ()>,
}

impl Migration {
    pub fn new<U, D>(
        name: impl Into<String>,
        up: impl IntoFunction<crate::Req, (), U>,
        down: impl IntoFunction<crate::Req, (), D>,
    ) -> Self {
        Self {
            name: name.into(),
            up: up.into_function(),
            down: down.into_function(),
        }
    }
}
