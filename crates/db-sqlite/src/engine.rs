use std::{
    num::NonZero,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use cargohold_contracts::{
    DatabaseError, Error, Result, Value,
    db::{PoolStatus, QueryResult},
    record_error,
};
use cargohold_sql::{Failure, Rows, Unique, statement_span};
use percent_encoding::percent_decode_str;
use tokio::{
    sync::{Mutex as Turn, OwnedMutexGuard, OwnedSemaphorePermit, Semaphore},
    task::spawn_blocking,
    time::timeout,
};
use tracing::{Span, trace, warn};
use turso_core::{
    ConnectOpts, ConstraintKind, Database, LimboError, Numeric, OpenOptions, SessionRole,
    StepResult, Value as Stored,
};
use turso_sqlite::SqliteDialect;

type Handle = Arc<turso_core::Connection>;
type Idle = Arc<Mutex<Vec<Handle>>>;

const MAX_CONNECTIONS: usize = 10;

pub struct Engine {
    database: Mutex<Option<Arc<Database>>>,
    idle: Idle,
    permits: Arc<Semaphore>,
    writer: Arc<Semaphore>,
    wait: Duration,
}

pub struct Connection {
    state: Arc<Turn<State>>,
    writer: Arc<Semaphore>,
    wait: Duration,
}

struct State {
    handle: Handle,
    idle: Idle,
    permit: OwnedSemaphorePermit,
    writing: Option<OwnedSemaphorePermit>,
    in_transaction: bool,
    unchecked: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Statement {
    text: String,
    binds: Vec<Stored>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Statement {
    pub fn new(text: impl Into<String>, binds: Vec<Option<&str>>) -> Self {
        let binds = binds.into_iter().map(|bind| match bind {
            Some(text) => Stored::build_text(text.to_string()),
            None => Stored::Null,
        });
        Self {
            text: text.into(),
            binds: binds.collect(),
        }
    }

    pub fn typed(text: impl Into<String>, binds: &[Value]) -> Self {
        let binds = binds.iter().map(|bind| match bind {
            Value::Null => Stored::Null,
            Value::Bool(value) => Stored::from_i64((*value).into()),
            Value::Number(number) => match number.as_i64() {
                Some(number) => Stored::from_i64(number),
                None => Stored::from_f64(number.as_f64().unwrap_or(f64::NAN)),
            },
            Value::String(text) => Stored::build_text(text.clone()),
            value => Stored::build_text(value.to_string()),
        });
        Self {
            text: text.into(),
            binds: binds.collect(),
        }
    }

    fn first_word(&self) -> &str {
        let text = self.text.trim_start();
        let end = text.find(|letter: char| !letter.is_ascii_alphabetic());
        &text[..end.unwrap_or(text.len())]
    }

    fn writes(&self) -> bool {
        !["select", "explain", "values"]
            .iter()
            .any(|word| self.first_word().eq_ignore_ascii_case(word))
    }
}

impl Engine {
    pub async fn open(url: &str, wait: Duration) -> Result<Self> {
        let path = path(url)?;
        let database = blocking(move || open(&path, wait)).await??;
        Ok(Self {
            database: Mutex::new(Some(database)),
            idle: Idle::default(),
            permits: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            writer: Arc::new(Semaphore::new(1)),
            wait,
        })
    }

    pub async fn get(&self) -> Result<Connection> {
        let permit = self.permits.clone().acquire_owned().await?;
        let idle = lock(&self.idle).pop();
        let handle = match idle {
            Some(handle) => handle,
            None => {
                let database = lock(&self.database).clone();
                let database = database.ok_or_else(|| Error::internal("The database is closed"))?;
                let wait = self.wait;
                blocking(move || connect(&database, wait)).await??
            }
        };
        let state = State {
            handle,
            idle: self.idle.clone(),
            permit,
            writing: None,
            in_transaction: false,
            unchecked: None,
        };
        Ok(Connection {
            state: Arc::new(Turn::new(state)),
            writer: self.writer.clone(),
            wait: self.wait,
        })
    }

    pub fn status(&self) -> PoolStatus {
        PoolStatus {
            idle: lock(&self.idle).len(),
            max: MAX_CONNECTIONS,
            used: MAX_CONNECTIONS - self.permits.available_permits(),
        }
    }

    pub async fn close(&self) -> Result<()> {
        self.permits.close();
        let database = lock(&self.database).take();
        let idle = std::mem::take(&mut *lock(&self.idle));
        blocking(move || {
            for handle in &idle {
                close(handle);
            }
            drop(database);
        })
        .await
    }
}

impl Connection {
    pub async fn run(
        &self,
        statements: Vec<Statement>,
        needs_transaction: bool,
    ) -> Result<Vec<Rows>, Failure> {
        let writes = statements.iter().any(Statement::writes);
        self.with(writes, needs_transaction, move |handle| {
            let results = statements.iter().map(|statement| {
                let mut rows = Rows::new();
                each_row(handle, statement, |_, row| {
                    rows.push(document(row)?);
                    Ok(())
                })?;
                Ok(rows)
            });
            results.collect()
        })
        .await
    }

    pub async fn query(
        &self,
        statement: Statement,
        needs_transaction: bool,
    ) -> Result<QueryResult, Failure> {
        let writes = statement.writes();
        self.with(writes, needs_transaction, move |handle| {
            let mut rows = Vec::new();
            let row_count = each_row(handle, &statement, |names, row| {
                let values = row.iter().map(value);
                rows.push(names.iter().cloned().zip(values).collect());
                Ok(())
            })?;
            Ok(QueryResult { rows, row_count })
        })
        .await
    }

    pub async fn run_script(&self, sql: String, needs_transaction: bool) -> Result<(), Failure> {
        let mut state = self.lock(true).await?;
        blocking(move || {
            let result = state.run_script(&sql, needs_transaction);
            if !state.is_open() {
                state.writing = None;
            }
            result
        })
        .await?
    }

    pub async fn commit(&self) -> Result<()> {
        self.end("commit").await
    }

    pub async fn rollback(&self) -> Result<()> {
        self.end("rollback").await
    }

    async fn end(&self, statement: &'static str) -> Result<()> {
        let mut state = self.state.clone().lock_owned().await;
        blocking(move || {
            if !std::mem::take(&mut state.in_transaction) {
                return Ok(());
            }
            let checked = match statement {
                "commit" => state.check_keys(),
                _ => Ok(()),
            };
            let result = match state.is_open() {
                true if checked.is_err() => checked,
                true => state.execute(statement).map_err(|failure| failure.error),
                false if statement == "commit" => Err(lost_transaction()),
                false => Ok(()),
            };
            if state.is_open() {
                let _ = state.handle.execute("rollback");
            }
            let restored = state.turn_keys_on();
            state.writing = None;
            result.and(restored)
        })
        .await?
    }

    async fn lock(&self, writes: bool) -> Result<OwnedMutexGuard<State>> {
        let mut state = self.state.clone().lock_owned().await;
        if writes && state.writing.is_none() {
            let turn = timeout(self.wait, self.writer.clone().acquire_owned()).await;
            let turn = turn.map_err(|_| Error::internal("The database is locked by another write"));
            state.writing = Some(turn??);
        }
        Ok(state)
    }

    async fn with<T: Send + 'static>(
        &self,
        writes: bool,
        needs_transaction: bool,
        work: impl FnOnce(&Handle) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure> {
        let mut state = self.lock(writes || needs_transaction).await?;
        blocking(move || {
            let result = state.run(needs_transaction, work);
            if !state.is_open() {
                state.writing = None;
            }
            result
        })
        .await?
    }
}

impl State {
    fn is_open(&self) -> bool {
        !self.handle.get_auto_commit()
    }

    fn run<T>(
        &mut self,
        needs_transaction: bool,
        work: impl FnOnce(&Handle) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        if self.in_transaction && !self.is_open() {
            return Err(lost_transaction().into());
        }
        if needs_transaction && !self.in_transaction {
            self.handle.execute("begin").map_err(failure)?;
            self.in_transaction = true;
        }
        work(&self.handle)
    }

    fn execute(&self, sql: &str) -> Result<(), Failure> {
        trace!("{sql}");
        spanned(sql, || self.handle.execute(sql).map_err(failure))
    }

    fn run_script(&mut self, sql: &str, needs_transaction: bool) -> Result<(), Failure> {
        if turns_keys_off(sql) {
            if self.in_transaction {
                return Err(Error::internal(
                    "SQLite can only rebuild tables at the start of a transaction. Run this \
                     script before anything else",
                )
                .into());
            }
            self.unchecked = Some(self.broken_keys()?);
            self.execute("pragma foreign_keys = off")?;
        }
        if needs_transaction {
            return self.run(true, |handle| handle.execute(sql).map_err(failure));
        }
        if !self.is_open() && !has_own_transaction(sql) {
            self.execute("begin")?;
        }
        let result = self
            .execute(sql)
            .and_then(|()| Ok(self.check_keys()?))
            .and_then(|()| match self.is_open() {
                true => self.execute("commit"),
                false => Ok(()),
            });
        if self.is_open() {
            let _ = self.execute("rollback");
        }
        result.and(self.turn_keys_on().map_err(Failure::from))
    }

    fn broken_keys(&self) -> Result<usize> {
        let mut count = 0;
        let check = Statement::new("pragma foreign_key_check", Vec::new());
        each_row(&self.handle, &check, |_, _| {
            count += 1;
            Ok(())
        })?;
        Ok(count)
    }

    fn check_keys(&self) -> Result<()> {
        match self.unchecked {
            Some(known) if self.broken_keys()? > known => Err(Error::internal(
                "Nothing was saved, because the change would leave references to missing documents",
            )),
            _ => Ok(()),
        }
    }

    fn turn_keys_on(&mut self) -> Result<()> {
        if self.unchecked.is_some() {
            self.execute("pragma foreign_keys = on")?;
            self.unchecked = None;
        }
        Ok(())
    }
}

fn first_statement(sql: &str) -> String {
    let statement = sql.split(';').next().unwrap_or_default();
    let words: String = statement.split_whitespace().collect();
    words.to_ascii_lowercase()
}

fn turns_keys_off(sql: &str) -> bool {
    ["off", "0", "false"]
        .iter()
        .any(|value| first_statement(sql).strip_prefix("pragmaforeign_keys=") == Some(value))
}

fn has_own_transaction(sql: &str) -> bool {
    let first = first_statement(sql);
    let is_pragma = first.starts_with("pragma") && !turns_keys_off(sql);
    is_pragma || first.starts_with("begin") || first.starts_with("vacuum")
}

impl Drop for State {
    fn drop(&mut self) {
        let is_clean = !self.is_open() || self.handle.execute("rollback").is_ok();
        let is_clean = is_clean && self.turn_keys_on().is_ok();
        if is_clean && !self.permit.semaphore().is_closed() {
            lock(&self.idle).push(self.handle.clone());
        } else {
            close(&self.handle);
        }
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    let span = Span::current();
    Ok(spawn_blocking(move || span.in_scope(work)).await?)
}

fn path(url: &str) -> Result<String> {
    if ["libsql:", "http:", "https:", "ws:", "wss:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        return Err(Error::not_implemented(
            "Connecting to a remote SQLite database",
        ));
    }
    let path = url.strip_prefix("file:").unwrap_or(url);
    if path.contains('?') {
        return Err(Error::not_implemented(
            "An address of a SQLite database with options",
        ));
    }
    let path = match path.strip_prefix("//") {
        Some(path) => path.strip_prefix("localhost").unwrap_or(path),
        None => path,
    };
    let path = percent_decode_str(path).decode_utf8()?;
    if path.is_empty() {
        return Err(Error::internal(
            "The address of the SQLite database is empty",
        ));
    }
    Ok(path.into_owned())
}

fn open(path: &str, wait: Duration) -> Result<Arc<Database>> {
    let started = Instant::now();
    loop {
        let options = OpenOptions::new(Arc::new(SqliteDialect));
        let result = Database::io_for_path(path).and_then(|io| Database::open(io, path, options));
        match result {
            Err(LimboError::LockingError(_)) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(LimboError::LockingError(_)) => {
                return Err(Error::internal(format!(
                    "Another process uses the SQLite database {path}. Only one process can open it at a time, so stop the other one first."
                )));
            }
            result => {
                return result.map_err(|error| {
                    Error::internal(format!("Cannot open the SQLite database {path}: {error}"))
                });
            }
        }
    }
}

fn connect(database: &Arc<Database>, wait: Duration) -> Result<Handle> {
    let options = ConnectOpts::new(SessionRole::Superuser);
    let handle = database.connect(options).map_err(database_error)?;
    handle.set_busy_timeout(wait);
    handle
        .execute("pragma foreign_keys = on")
        .map_err(database_error)?;
    Ok(handle)
}

fn close(handle: &Handle) {
    if let Err(error) = handle.close() {
        warn!("Cannot close the SQLite database cleanly: {error}");
    }
}

fn each_row(
    handle: &Handle,
    statement: &Statement,
    read: impl FnMut(&[String], &[Stored]) -> Result<()>,
) -> Result<u64, Failure> {
    trace!(binds = ?statement.binds, "{}", statement.text);
    spanned(&statement.text, || read_rows(handle, statement, read))
}

fn spanned<T>(text: &str, work: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
    let span = statement_span("sqlite", text);
    let result = span.in_scope(work);
    result.inspect_err(|failure| record_error(&span, &failure.error))
}

fn read_rows(
    handle: &Handle,
    statement: &Statement,
    mut read: impl FnMut(&[String], &[Stored]) -> Result<()>,
) -> Result<u64, Failure> {
    let mut prepared = handle.prepare(&statement.text).map_err(failure)?;
    let first = prepared.parameters().name(NonZero::<usize>::MIN);
    let has_names = first.is_some_and(|name| name.starts_with('$'));
    for (number, bind) in (1..).zip(&statement.binds) {
        let index = match has_names {
            true => prepared.parameter_index(&format!("${number}")),
            false => NonZero::new(number),
        };
        if let Some(index) = index {
            prepared.bind_at(index, bind.clone()).map_err(failure)?;
        }
    }
    let names = (0..prepared.num_columns()).map(|index| prepared.get_column_name(index).into());
    let names: Vec<String> = names.collect();
    let mut count = 0;
    loop {
        match prepared.step_with_structured_errors().map_err(failure)? {
            StepResult::Row => {
                if let Some(row) = prepared.row() {
                    let row: Vec<_> = row.get_values().cloned().collect();
                    read(&names, &row)?;
                    count += 1;
                }
            }
            StepResult::Done if names.is_empty() => {
                return Ok(prepared.n_change().try_into().unwrap_or_default());
            }
            StepResult::Done => return Ok(count),
            StepResult::Interrupt | StepResult::Busy => return Err(failure(LimboError::Busy)),
            StepResult::IO | StepResult::Yield | StepResult::Sleep { .. } => {
                prepared.get_pager().io.step().map_err(failure)?;
            }
        }
    }
}

fn document(row: &[Stored]) -> Result<Value> {
    Ok(match row.first() {
        Some(Stored::Text(text)) => serde_json::from_str(text.as_str())?,
        Some(stored) => value(stored),
        None => Value::Null,
    })
}

fn value(stored: &Stored) -> Value {
    match stored {
        Stored::Null => Value::Null,
        Stored::Numeric(Numeric::Integer(number)) => (*number).into(),
        Stored::Numeric(Numeric::Float(number)) => f64::from(*number).into(),
        Stored::Text(text) => text.as_str().into(),
        Stored::Blob(bytes) => bytes.iter().copied().collect(),
    }
}

fn failure(error: LimboError) -> Failure {
    let unique = match &error {
        LimboError::ConstraintViolation(violation) if violation.kind == ConstraintKind::Unique => {
            violation.column_names.first().map(|column| Unique {
                constraint: Some(format!("{column}_idx")),
                detail: Some(format!("Key ({column})=(?)")),
            })
        }
        _ => None,
    };
    Failure {
        unique,
        error: database_error(error),
    }
}

fn database_error(error: LimboError) -> Error {
    let violation = match &error {
        LimboError::ConstraintViolation(violation) => Some(violation),
        _ => None,
    };
    Error::database(DatabaseError {
        code: code(&error).into(),
        message: error.to_string(),
        constraint: violation.and_then(|violation| violation.index_name.clone()),
        detail: None,
        table: violation.and_then(|violation| violation.table_name.clone()),
    })
}

fn code(error: &LimboError) -> &'static str {
    match error {
        LimboError::ConstraintViolation(violation) => match violation.kind {
            ConstraintKind::PrimaryKey => "SQLITE_CONSTRAINT_PRIMARYKEY",
            ConstraintKind::Unique => "SQLITE_CONSTRAINT_UNIQUE",
            ConstraintKind::ForeignKey => "SQLITE_CONSTRAINT_FOREIGNKEY",
            ConstraintKind::NotNull => "SQLITE_CONSTRAINT_NOTNULL",
            ConstraintKind::Check => "SQLITE_CONSTRAINT_CHECK",
            ConstraintKind::Trigger => "SQLITE_CONSTRAINT_TRIGGER",
            ConstraintKind::Datatype => "SQLITE_CONSTRAINT_DATATYPE",
            ConstraintKind::Other => "SQLITE_CONSTRAINT",
        },
        LimboError::ForeignKeyConstraint(_) => "SQLITE_CONSTRAINT_FOREIGNKEY",
        LimboError::Constraint(_) => "SQLITE_CONSTRAINT",
        LimboError::Raise(_, error) => code(error),
        LimboError::Busy | LimboError::BusySnapshot | LimboError::StatementsInProgress(_) => {
            "SQLITE_BUSY"
        }
        LimboError::DatatypeMismatch => "SQLITE_MISMATCH",
        LimboError::DatabaseFull => "SQLITE_FULL",
        _ => "SQLITE_ERROR",
    }
}

fn lost_transaction() -> Error {
    Error::internal("Nothing was saved, because an earlier error ended the transaction")
}
