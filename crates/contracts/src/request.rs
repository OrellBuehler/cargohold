use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    future::Future,
    ops::Deref,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;
use http::{HeaderMap, Method, Uri};
use serde::{Deserialize, Serialize};

use crate::{
    Body, Cms, Document, FallbackLocale, File, Find, I18n, Id, Locale, Operation, Page, Populate,
    Result, Select, TransactionId, Value,
    db::{DbContext, ExecuteScript, PredefinedMigration},
    macros::model,
    present,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Api {
    #[serde(rename = "REST")]
    Rest,
    GraphQL,
    #[default]
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "MCP")]
    Mcp,
}

pub const WITHOUT_HEADERS: &str = "without headers";

#[derive(Clone)]
pub struct Req(Arc<ReqParts>);

#[derive(Clone)]
pub struct ReqParts {
    pub cms: Cms,
    pub api: Api,
    pub method: Method,
    pub uri: Uri,
    pub headers: Arc<HeaderMap>,
    pub query: Arc<Document>,
    pub route_params: Arc<Document>,
    pub user: Option<User>,
    pub locale: Option<Locale>,
    pub fallback_locale: Option<FallbackLocale>,
    pub i18n: I18n,
    pub operation: Option<Operation>,
    pub transaction: Option<TransactionId>,
    pub follow_ups: FollowUps,
    pub context: Context,
    pub marks: Context,
    pub response_headers: ResponseHeaders,
    pub data: Option<Arc<Value>>,
    pub file: Option<Arc<File>>,
    pub files: Arc<BTreeMap<String, Vec<File>>>,
    pub is_file_transform: bool,
    pub body: RequestBody,
    pub data_loader: Arc<dyn DataLoader>,
}

impl Req {
    pub fn new(parts: ReqParts) -> Self {
        Self(Arc::new(parts))
    }

    pub fn with(&self, change: impl FnOnce(&mut ReqParts)) -> Self {
        let mut parts = ReqParts::clone(&self.0);
        change(&mut parts);
        Self::new(parts)
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.t(key)
    }

    pub fn t_with(&self, key: &str, vars: &Document) -> String {
        self.i18n.t_with(key, vars)
    }

    fn db_context(&self) -> DbContext {
        DbContext {
            transaction: self.transaction.clone(),
            i18n: self.i18n.clone(),
        }
    }

    pub async fn execute_script(&self, sql: impl Into<String>) -> Result<()> {
        let script = ExecuteScript::new(sql);
        self.cms.db.execute_script(&self.db_context(), script).await
    }

    pub async fn predefined_migration(&self, migration: PredefinedMigration) -> Result<()> {
        let ctx = self.db_context();
        self.cms.db.predefined_migration(&ctx, migration).await
    }

    pub async fn transaction<T, F>(&self, work: impl FnOnce(Self) -> F) -> Result<T>
    where
        F: Future<Output = Result<T>>,
    {
        if self.transaction.is_some() {
            return work(self.clone()).await;
        }
        let Some(id) = self.cms.db.begin_transaction().await? else {
            return self.without_transaction(work).await;
        };
        let mut open = OpenTransaction {
            cms: &self.cms,
            id: Some(id),
        };
        if let Some(id) = &open.id {
            id.state().is_owned = true;
        }
        let req = self.with(|parts| parts.transaction = open.id.clone());
        let result = work(req).await;
        let Some(id) = open.id.take() else {
            return result;
        };
        id.state().is_owned = false;
        match result {
            Ok(value) => {
                self.cms.commit_transaction(&id).await?;
                Ok(value)
            }
            Err(error) => {
                let _ = self.cms.rollback_transaction(&id).await;
                Err(error)
            }
        }
    }

    pub async fn without_transaction<T, F>(&self, work: impl FnOnce(Self) -> F) -> Result<T>
    where
        F: Future<Output = Result<T>>,
    {
        if self.transaction.is_none() && self.follow_ups.is_open() {
            return work(self.clone()).await;
        }
        let follow_ups = FollowUps::open();
        let req = self.with(|parts| parts.follow_ups = follow_ups.clone());
        let result = work(req).await;
        let outcome = match result {
            Ok(_) => Outcome::Saved,
            Err(_) => Outcome::Unknown,
        };
        follow_ups.run(None, outcome).await;
        result
    }

    pub fn after_transaction<F>(&self, follow_up: impl FnOnce(Outcome) -> F + Send + 'static)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let follow_ups = match &self.transaction {
            Some(_) => self.cms.follow_ups(),
            None => &self.follow_ups,
        };
        let follow_up = Box::new(|outcome| Box::pin(follow_up(outcome)) as _);
        follow_ups.add(self.transaction.clone(), follow_up);
    }
}

struct OpenTransaction<'a> {
    cms: &'a Cms,
    id: Option<TransactionId>,
}

impl Drop for OpenTransaction<'_> {
    fn drop(&mut self) {
        if let Some(id) = &self.id {
            self.cms.db.abandon_transaction(id);
            self.cms.follow_ups().take(Some(id));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    RolledBack,
    Unknown,
}

type FollowUp = Box<dyn FnOnce(Outcome) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

#[derive(Clone, Default)]
pub struct FollowUps(Arc<Mutex<Waiting>>);

#[derive(Default)]
struct Waiting {
    follow_ups: HashMap<Option<TransactionId>, Vec<FollowUp>>,
    is_open: bool,
}

impl FollowUps {
    fn open() -> Self {
        let waiting = Waiting {
            is_open: true,
            ..Waiting::default()
        };
        Self(Arc::new(Mutex::new(waiting)))
    }

    fn is_open(&self) -> bool {
        lock(&self.0).is_open
    }

    fn add(&self, id: Option<TransactionId>, follow_up: FollowUp) {
        let waiting = &mut lock(&self.0).follow_ups;
        waiting.entry(id).or_default().push(follow_up);
    }

    fn take(&self, id: Option<&TransactionId>) -> Vec<FollowUp> {
        let mut waiting = lock(&self.0);
        let found = waiting.follow_ups.remove(&id.cloned()).unwrap_or_default();
        waiting.is_open &= !found.is_empty();
        found
    }

    pub(crate) async fn run(&self, id: Option<&TransactionId>, outcome: Outcome) {
        loop {
            let follow_ups = self.take(id);
            if follow_ups.is_empty() {
                return;
            }
            for follow_up in follow_ups {
                follow_up(outcome).await;
            }
        }
    }
}

impl Deref for Req {
    type Target = ReqParts;

    fn deref(&self) -> &ReqParts {
        &self.0
    }
}

impl fmt::Debug for Req {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Req")
            .field("api", &self.api)
            .field("method", &self.method)
            .field("path", &self.uri.path())
            .field("transaction", &self.transaction)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug, Default)]
pub struct Context(Arc<Mutex<Document>>);

impl Context {
    pub fn get(&self, key: &str) -> Option<Value> {
        lock(&self.0).get(key).cloned()
    }

    pub fn set(&self, key: impl Into<String>, value: impl Into<Value>) {
        lock(&self.0).insert(key.into(), value.into());
    }

    pub fn remove(&self, key: &str) -> Option<Value> {
        lock(&self.0).shift_remove(key)
    }

    pub fn extend(&self, values: Document) {
        lock(&self.0).extend(values);
    }

    pub fn to_document(&self) -> Document {
        lock(&self.0).clone()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ResponseHeaders(Arc<Mutex<HeaderMap>>);

impl ResponseHeaders {
    pub fn update(&self, change: impl FnOnce(&mut HeaderMap)) {
        change(&mut lock(&self.0));
    }

    pub fn to_headers(&self) -> HeaderMap {
        lock(&self.0).clone()
    }
}

#[derive(Clone, Debug, Default)]
pub struct RequestBody(Arc<Mutex<Body>>);

impl RequestBody {
    pub fn new(body: Body) -> Self {
        Self(Arc::new(Mutex::new(body)))
    }

    pub fn take(&self) -> Body {
        std::mem::take(&mut lock(&self.0))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct User(Arc<Document>);

impl User {
    pub fn new(collection: &str, mut document: Document) -> Self {
        document.insert("collection".into(), collection.into());
        document.into()
    }

    pub fn collection(&self) -> &str {
        self.0
            .get("collection")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    pub fn to_document(&self) -> Document {
        Document::clone(&self.0)
    }
}

impl From<Document> for User {
    fn from(document: Document) -> Self {
        Self(Arc::new(document))
    }
}

impl Deref for User {
    type Target = Document;

    fn deref(&self) -> &Document {
        &self.0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestOptions {
    #[serde(skip)]
    pub req: Option<Req>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub user: Option<Option<User>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<Locale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_locale: Option<FallbackLocale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<Document>,
}

#[async_trait]
pub trait DataLoader: Send + Sync {
    async fn load(&self, req: &Req, args: Load) -> Result<Option<Document>>;
    async fn find(&self, req: &Req, args: Find) -> Result<Page>;
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Load(collection: String, id: Id) {
        current_depth: Option<i64>,
        depth: Option<i64>,
        draft: bool,
        override_access: bool,
        populate: Option<Populate>,
        select: Option<Select>,
        show_hidden_fields: bool,
    }
}
