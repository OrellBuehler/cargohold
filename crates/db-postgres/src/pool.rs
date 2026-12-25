use std::{
    error::Error as StdError,
    ops::Deref,
    pin::Pin,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
};

use cargohold_contracts::{Error, Result, Value};
use cargohold_sql::{Failure, Rows, Sql, Unique};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_postgres::{
    Client, Config,
    error::SqlState,
    types::{Format, FromSql, IsNull, ToSql, Type, private::BytesMut, to_sql_checked},
};
use tracing::{trace, warn};

use crate::{tls::Tls, url::parse};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Pool {
    config: Config,
    tls: Tls,
    idle: Arc<Mutex<Vec<Client>>>,
    permits: Arc<Semaphore>,
}

pub(crate) struct Connection {
    client: Option<Client>,
    idle: Arc<Mutex<Vec<Client>>>,
    permit: OwnedSemaphorePermit,
    is_open: AtomicBool,
    sending: Mutex<()>,
}

type Running<'q> = Pin<Box<dyn Future<Output = Result<Rows, Failure>> + Send + 'q>>;

#[derive(Debug)]
struct Text<'a>(Option<&'a str>);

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
    pub async fn connect(url: &str, max_connections: usize) -> Result<Self> {
        let (config, tls) = parse(url)?;
        let pool = Self {
            config,
            tls,
            idle: Arc::default(),
            permits: Arc::new(Semaphore::new(max_connections)),
        };
        pool.get().await?;
        Ok(pool)
    }

    pub async fn get(&self) -> Result<Connection> {
        let permit = self.permits.clone().acquire_owned().await?;
        let idle = std::iter::from_fn(|| lock(&self.idle).pop()).find(|client| !client.is_closed());
        let client = match idle {
            Some(client) => client,
            None => {
                let connected = self.config.connect(self.tls.clone()).await;
                let (client, connection) = connected.map_err(|error| {
                    let reason = reason(&error);
                    Error::internal(format!("Cannot connect to Postgres: {reason}"))
                })?;
                tokio::spawn(async move {
                    if let Err(error) = connection.await {
                        warn!("Lost a connection to Postgres: {}", reason(&error));
                    }
                });
                client
            }
        };
        Ok(Connection {
            client: Some(client),
            idle: self.idle.clone(),
            permit,
            is_open: AtomicBool::new(false),
            sending: Mutex::default(),
        })
    }

    pub fn close(&self) {
        self.permits.close();
        lock(&self.idle).clear();
    }
}

impl Connection {
    pub async fn run(
        &self,
        statements: Vec<Sql>,
        needs_transaction: bool,
    ) -> Result<Vec<Rows>, Failure> {
        let begin = Sql::from("begin");
        let mut rendered: Vec<_> = statements.iter().map(Sql::render).collect();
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
                    rendered.insert(0, begin.render());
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
        }
        let rows = results.into_iter().flatten();
        let mut rows = rows.collect::<Result<Vec<_>, _>>()?;
        rows.drain(..added);
        Ok(rows)
    }

    async fn query(&self, text: String, binds: Vec<Option<&str>>) -> Result<Rows, Failure> {
        trace!(?binds, "{text}");
        let binds: Vec<_> = binds.into_iter().map(Text).collect();
        let binds: Vec<(&(dyn ToSql + Sync), Type)> = binds
            .iter()
            .map(|bind| (bind as &(dyn ToSql + Sync), Type::UNKNOWN))
            .collect();
        let rows = self.query_typed(&text, &binds).await.map_err(failure)?;
        let rows = rows.iter().map(|row| {
            let Json(value) = row.try_get(0)?;
            Ok(value)
        });
        rows.collect::<Result<_, tokio_postgres::Error>>()
            .map_err(failure)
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

pub(crate) fn failure(error: tokio_postgres::Error) -> Failure {
    let database_error = error.as_db_error();
    let unique = database_error
        .filter(|error| *error.code() == SqlState::UNIQUE_VIOLATION)
        .map(|error| Unique {
            constraint: error.constraint().map(Into::into),
            detail: error.detail().map(Into::into),
        });
    let error = match database_error {
        Some(error) => Error::internal(error.message()),
        None => Error::internal(reason(&error)),
    };
    Failure { unique, error }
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
            lock(&self.idle).push(client);
        }
    }
}
