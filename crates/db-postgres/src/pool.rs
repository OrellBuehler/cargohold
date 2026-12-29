use std::{
    error::Error as StdError,
    ops::Deref,
    pin::Pin,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
    time::{Duration, Instant},
};

use cargohold_contracts::{
    DatabaseError, Error, Result, Value,
    db::{PoolStatus, Query, QueryResult},
    record_error,
};
use cargohold_sql::{Failure, Rows, Sql, Unique, statement_span};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::sleep,
};
use tokio_postgres::{
    Client, Config,
    error::SqlState,
    types::{Format, FromSql, IsNull, ToSql, Type, private::BytesMut, to_sql_checked},
};
use tracing::{Instrument, info, trace, warn};

use cargohold_migrate::quote;

use crate::{query::query, tls::Tls, url::parse};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Idle {
    client: Client,
    since: Instant,
}

pub(crate) struct Pool {
    config: Config,
    tls: Tls,
    schema: Option<Arc<str>>,
    idle: Arc<Mutex<Vec<Idle>>>,
    max_connections: usize,
    permits: Arc<Semaphore>,
}

pub(crate) struct Connection {
    client: Option<Client>,
    schema: Option<Arc<str>>,
    idle: Arc<Mutex<Vec<Idle>>>,
    permit: OwnedSemaphorePermit,
    is_open: AtomicBool,
    failure: Mutex<Option<String>>,
    sending: Mutex<()>,
}

type Running<'q> = Pin<Box<dyn Future<Output = Result<Rows, Failure>> + Send + 'q>>;

#[derive(Debug)]
pub(crate) struct Text<'a>(pub Option<&'a str>);

impl ToSql for Text<'_> {
    fn to_sql(
        &self,
        _type: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn StdError + Sync + Send>> {
        match self.0 {
            Some(text) => {
                out.extend_from_slice(text.as_bytes());
                Ok(IsNull::No)
            }
            None => Ok(IsNull::Yes),
        }
    }

    fn accepts(_type: &Type) -> bool {
        true
    }

    fn encode_format(&self, _type: &Type) -> Format {
        Format::Text
    }

    to_sql_checked!();
}

struct Json(Value);

impl<'a> FromSql<'a> for Json {
    fn from_sql(_type: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn StdError + Sync + Send>> {
        Ok(Self(serde_json::from_slice(raw)?))
    }

    fn accepts(kind: &Type) -> bool {
        *kind == Type::JSON
    }
}

impl Pool {
    pub fn new(
        url: &str,
        max_connections: usize,
        idle_timeout: Duration,
        schema: Option<&str>,
    ) -> Result<Self> {
        let (config, tls) = parse(url)?;
        let idle = Arc::default();
        if !idle_timeout.is_zero() {
            tokio::spawn(close_idle(Arc::downgrade(&idle), idle_timeout));
        }
        Ok(Self {
            config,
            tls,
            schema: schema.map(Into::into),
            idle,
            max_connections,
            permits: Arc::new(Semaphore::new(max_connections)),
        })
    }

    async fn open(&self, config: &Config) -> Result<Client, tokio_postgres::Error> {
        let (client, connection) = config.connect(self.tls.clone()).await?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                warn!("Lost a connection to Postgres: {}", reason(&error));
            }
        });
        Ok(client)
    }

    pub async fn create_missing_database(&self) -> Result<()> {
        let Err(error) = self.open(&self.config).await else {
            return Ok(());
        };
        if error.code() != Some(&SqlState::INVALID_CATALOG_NAME) {
            return Err(cannot_connect(&error));
        }
        let name = self.config.get_dbname().or(self.config.get_user());
        let name = name.unwrap_or_default();
        info!("The database {name} does not exist, creating it");
        let client = self.open(self.config.clone().dbname("postgres")).await;
        let client = client.map_err(|error| cannot_connect(&error))?;
        let created = client
            .batch_execute(&format!("create database {}", quote(name)))
            .await;
        match created {
            Err(error) if error.code() != Some(&SqlState::DUPLICATE_DATABASE) => {
                Err(Error::internal(format!(
                    "Cannot create the database {name}: {}",
                    reason(&error)
                )))
            }
            _ => Ok(()),
        }
    }

    pub async fn create_missing_schema(&self) -> Result<()> {
        let Some(name) = &self.schema else {
            return Ok(());
        };
        let client = self.get().await?;
        let exists = "select from pg_namespace where nspname = $1";
        let found = client.query_opt(exists, &[&&**name]).await;
        if found.map_err(database_error)?.is_some() {
            return Ok(());
        }
        let create = format!("create schema if not exists {}", quote(name));
        client.batch_execute(&create).await.map_err(database_error)
    }

    pub async fn get(&self) -> Result<Connection> {
        let permit = self.permits.clone().acquire_owned().await?;
        let mut idle = std::iter::from_fn(|| lock(&self.idle).pop());
        let client = match idle.find(|idle| !idle.client.is_closed()) {
            Some(idle) => idle.client,
            None => {
                let client = self.open(&self.config).await;
                client.map_err(|error| cannot_connect(&error))?
            }
        };
        Ok(Connection {
            client: Some(client),
            schema: self.schema.clone(),
            idle: self.idle.clone(),
            permit,
            is_open: AtomicBool::new(false),
            failure: Mutex::default(),
            sending: Mutex::default(),
        })
    }

    pub fn status(&self) -> PoolStatus {
        PoolStatus {
            idle: lock(&self.idle).len(),
            max: self.max_connections,
            used: self.max_connections - self.permits.available_permits(),
        }
    }

    pub fn close(&self) {
        self.permits.close();
        lock(&self.idle).clear();
    }
}

async fn close_idle(idle: Weak<Mutex<Vec<Idle>>>, timeout: Duration) {
    loop {
        sleep(timeout).await;
        let Some(idle) = idle.upgrade() else {
            return;
        };
        lock(&idle).retain(|idle| idle.since.elapsed() < timeout);
    }
}

impl Connection {
    pub async fn run(
        &self,
        statements: Vec<Sql>,
        needs_transaction: bool,
    ) -> Result<Vec<Rows>, Failure> {
        let begin = Sql::from("begin");
        let mut rendered: Vec<_> = statements
            .iter()
            .map(|sql| sql.render(self.schema.as_deref()))
            .collect();
        let mut has_sent = false;
        let mut added = 0;
        let mut pending: Vec<Running<'_>> = Vec::new();
        let mut results: Vec<Option<Result<Rows, Failure>>> = Vec::new();
        let last = rendered.last().map(|(text, _)| text.clone());
        let ends = matches!(last.as_deref(), Some("commit" | "rollback"));
        std::future::poll_fn(|cx| {
            let sending = (!has_sent).then(|| lock(&self.sending));
            if !has_sent {
                has_sent = true;
                let starts = rendered.first().is_some_and(|(text, _)| text == "begin");
                let was_open = self
                    .is_open
                    .swap(needs_transaction || starts, Ordering::AcqRel);
                if needs_transaction && !was_open {
                    rendered.insert(0, begin.render(None));
                    added = 1;
                } else if was_open {
                    self.is_open.store(true, Ordering::Release);
                }
                for (text, binds) in rendered.drain(..) {
                    pending.push(Box::pin(self.query(text, binds)));
                    results.push(None);
                }
            }
            let mut is_done = true;
            for (query, result) in pending.iter_mut().zip(&mut results) {
                if result.is_none() {
                    match query.as_mut().poll(cx) {
                        Poll::Ready(output) => *result = Some(output),
                        Poll::Pending => is_done = false,
                    }
                }
            }
            drop(sending);
            if is_done {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
        if ends {
            self.is_open.store(false, Ordering::Release);
            *lock(&self.failure) = None;
        }
        if let Some(Err(failure)) = results.iter().flatten().find(|result| result.is_err()) {
            self.failed(&failure.error);
        }
        let rows = results.into_iter().flatten();
        let mut rows = rows.collect::<Result<Vec<_>, _>>()?;
        rows.drain(..added);
        Ok(rows)
    }

    async fn query(&self, text: String, binds: Vec<Option<&str>>) -> Result<Rows, Failure> {
        trace!(?binds, "{text}");
        let span = statement_span("postgresql", &text);
        let result = self.send(&text, binds).instrument(span.clone()).await;
        result.inspect_err(|failure| record_error(&span, &failure.error))
    }

    async fn send(&self, text: &str, binds: Vec<Option<&str>>) -> Result<Rows, Failure> {
        let binds: Vec<_> = binds.into_iter().map(Text).collect();
        let binds: Vec<(&(dyn ToSql + Sync), Type)> = binds
            .iter()
            .map(|bind| (bind as &(dyn ToSql + Sync), Type::UNKNOWN))
            .collect();
        let rows = self.query_typed(text, &binds).await.map_err(failure)?;
        let rows = rows.iter().map(|row| {
            let Json(value) = row.try_get(0)?;
            Ok(value)
        });
        rows.collect::<Result<_, tokio_postgres::Error>>()
            .map_err(failure)
    }

    pub async fn run_script(&self, sql: &str) -> Result<()> {
        let result = async { self.batch_execute(sql).await.map_err(database_error) };
        self.watch(sql, result).await
    }

    pub async fn run_query(&self, args: &Query) -> Result<QueryResult> {
        self.watch(&args.statement, query(self, self.is_open(), args))
            .await
    }

    async fn watch<T>(&self, sql: &str, result: impl Future<Output = Result<T>>) -> Result<T> {
        let span = statement_span("postgresql", sql);
        let result = result.instrument(span.clone()).await;
        result.inspect_err(|error| {
            record_error(&span, error);
            self.failed(error);
        })
    }

    fn failed(&self, error: &Error) {
        if self.is_open() {
            lock(&self.failure).get_or_insert_with(|| error.message.clone());
        }
    }

    pub fn failure(&self) -> Option<String> {
        lock(&self.failure).clone()
    }

    pub fn is_open(&self) -> bool {
        self.is_open.load(Ordering::Acquire)
    }
}

fn reason(error: &tokio_postgres::Error) -> String {
    match error.source() {
        Some(source) if !error.to_string().contains(&source.to_string()) => {
            format!("{error}: {source}")
        }
        _ => error.to_string(),
    }
}

fn cannot_connect(error: &tokio_postgres::Error) -> Error {
    Error::internal(format!("Cannot connect to Postgres: {}", reason(error)))
}

fn failure(error: tokio_postgres::Error) -> Failure {
    let unique = error
        .as_db_error()
        .filter(|error| *error.code() == SqlState::UNIQUE_VIOLATION)
        .map(|error| Unique {
            constraint: error.constraint().map(Into::into),
            detail: error.detail().map(Into::into),
        });
    Failure {
        unique,
        error: self::database_error(error),
    }
}

pub(crate) fn database_error(error: tokio_postgres::Error) -> Error {
    match error.as_db_error() {
        Some(error) => Error::database(DatabaseError {
            code: error.code().code().into(),
            message: error.message().into(),
            constraint: error.constraint().map(Into::into),
            detail: error.detail().map(Into::into),
            table: error.table().map(Into::into),
        }),
        None => Error::internal(reason(&error)),
    }
}

impl Deref for Connection {
    type Target = Client;

    fn deref(&self) -> &Client {
        self.client
            .as_ref()
            .expect("a connection in use has a client")
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(client) = self.client.take()
            && !client.is_closed()
            && !self.is_open()
            && !self.permit.semaphore().is_closed()
        {
            let since = Instant::now();
            lock(&self.idle).push(Idle { client, since });
        }
    }
}
