use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use cargohold::{
    Database, DatabaseAdapter, Document, Error, IdType, Memory, Page, Result, SanitizedConfig,
    TotalDocs, TransactionId,
    db::{self, DbContext},
};

pub type Log = Arc<Mutex<Vec<String>>>;

pub fn refusing(log: &Log, refused: &str) -> impl DatabaseAdapter + Clone + 'static {
    Refusing {
        log: log.clone(),
        refused: refused.into(),
    }
}

#[derive(Clone, Debug)]
struct Refusing {
    log: Log,
    refused: String,
}

struct RefusingDatabase {
    inner: Arc<dyn Database>,
    parts: Refusing,
    is_aborted: AtomicBool,
}

#[async_trait]
impl DatabaseAdapter for Refusing {
    fn name(&self) -> &str {
        Memory.name()
    }

    fn default_id_type(&self) -> IdType {
        Memory.default_id_type()
    }

    fn allow_id_on_create(&self) -> bool {
        Memory.allow_id_on_create()
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        Ok(Arc::new(RefusingDatabase {
            inner: Memory.connect(config).await?,
            parts: self.clone(),
            is_aborted: AtomicBool::new(false),
        }))
    }
}

impl RefusingDatabase {
    fn note(&self, step: &str) {
        self.parts.log.lock().unwrap().push(step.into());
    }

    fn check(&self) -> Result<()> {
        match self.is_aborted.load(Ordering::Relaxed) {
            true => Err(Error::internal("the transaction is aborted")),
            false => Ok(()),
        }
    }

    fn write(&self, step: &str) -> Result<()> {
        self.note(step);
        self.check()?;
        if step == self.parts.refused {
            self.is_aborted.store(true, Ordering::Relaxed);
            return Err(Error::internal(format!("{step} is refused")));
        }
        Ok(())
    }

    fn end(&self, step: &str) {
        self.note(step);
        self.is_aborted.store(false, Ordering::Relaxed);
    }
}

#[async_trait]
impl Database for RefusingDatabase {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn default_id_type(&self) -> IdType {
        self.inner.default_id_type()
    }

    async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
        self.note("begin");
        Ok(Some("one".into()))
    }

    async fn commit_transaction(&self, _: &TransactionId) -> Result<()> {
        self.end("commit");
        Ok(())
    }

    async fn rollback_transaction(&self, _: &TransactionId) -> Result<()> {
        self.end("rollback");
        Ok(())
    }

    async fn create(&self, ctx: &DbContext, args: db::Create) -> Result<Document> {
        self.inner.create(ctx, args).await
    }

    async fn find(&self, ctx: &DbContext, args: db::Find) -> Result<Page> {
        self.check()?;
        self.inner.find(ctx, args).await
    }

    async fn count(&self, ctx: &DbContext, args: db::Count) -> Result<TotalDocs> {
        self.check()?;
        self.inner.count(ctx, args).await
    }

    async fn update_one(&self, ctx: &DbContext, args: db::UpdateOne) -> Result<Option<Document>> {
        let id = args.id.as_ref().map(ToString::to_string);
        self.write(&format!("update {}", id.unwrap_or_default()))?;
        self.inner.update_one(ctx, args).await
    }

    async fn delete_many(&self, _: &DbContext, args: db::DeleteMany) -> Result<()> {
        self.write(&format!("delete from {}", args.collection))
    }
}
