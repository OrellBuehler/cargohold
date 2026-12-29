mod connections;
mod database;
mod handlers;
mod pool;
mod query;
mod tls;
mod url;

use std::{path::PathBuf, sync::Arc, time::Duration};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, IdType, Result, SanitizedConfig,
    db::{CreateMigration, CreatedMigration, Migration, Migrations},
};
use cargohold_migrate::{TablesFilter, create};
use cargohold_sql::{Dialect, Options, SchemaHook, Store};

use crate::{
    connections::Connections,
    database::PostgresDatabase,
    handlers::{check_extensions, create_extensions},
    pool::Pool,
};

pub use cargohold_sql::{
    Column, ColumnDefault, ColumnKind, Comparison, ForeignKey, IdColumn, Index, OnDelete, Operand,
    OperatorHandler, Reference, Schema, Sql, Table,
};
pub use handlers::postgres_unaccent;

#[derive(Clone, Debug)]
pub struct Postgres {
    url: Url,
    max_connections: usize,
    idle_timeout: Duration,
    transactions: bool,
    bulk_operations_single_transaction: bool,
    read_replicas: Vec<Url>,
    read_replicas_after_write_interval: Duration,
    create_database: bool,
    migrations: Migrations,
    migration_dir: PathBuf,
    tables_filter: TablesFilter,
    allow_id_on_create: bool,
    options: Options,
    extensions: Vec<String>,
    operator_handlers: Vec<OperatorHandler>,
}

#[derive(Clone)]
struct Url(String);

impl std::fmt::Debug for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Url")
    }
}

pub fn postgres(url: impl Into<String>) -> Postgres {
    Postgres {
        url: Url(url.into()),
        max_connections: 10,
        idle_timeout: Duration::from_secs(10),
        transactions: true,
        bulk_operations_single_transaction: false,
        read_replicas: Vec::new(),
        read_replicas_after_write_interval: Duration::from_secs(2),
        create_database: true,
        migrations: Migrations {
            list: Vec::new(),
            run_on_start: false,
            push_in_development: true,
        },
        migration_dir: "src/migrations".into(),
        tables_filter: TablesFilter::default(),
        allow_id_on_create: false,
        options: Options::new(Dialect::Postgres),
        extensions: Vec::new(),
        operator_handlers: Vec::new(),
    }
}

impl Postgres {
    pub fn max_connections(mut self, max_connections: usize) -> Self {
        self.max_connections = max_connections;
        self
    }

    pub fn idle_timeout(mut self, timeout: Duration) -> Self {
        self.idle_timeout = timeout;
        self
    }

    pub fn transactions(mut self, transactions: bool) -> Self {
        self.transactions = transactions;
        self
    }

    pub fn bulk_operations_single_transaction(mut self, single: bool) -> Self {
        self.bulk_operations_single_transaction = single;
        self
    }

    pub fn push(mut self, push: bool) -> Self {
        self.migrations.push_in_development = push;
        self
    }

    pub fn tables_filter(mut self, patterns: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.tables_filter = TablesFilter(patterns.into_iter().map(Into::into).collect());
        self
    }

    pub fn migrations(mut self, list: Vec<Migration>) -> Self {
        self.migrations.list = list;
        self
    }

    pub fn migration_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.migration_dir = directory.into();
        self
    }

    pub fn migrate_on_start(mut self, migrate: bool) -> Self {
        self.migrations.run_on_start = migrate;
        self
    }

    pub fn id_type(mut self, id: IdColumn) -> Self {
        self.options.id = id;
        self
    }

    pub fn allow_id_on_create(mut self, allow: bool) -> Self {
        self.allow_id_on_create = allow;
        self
    }

    pub fn blocks_as_json(mut self, blocks_as_json: bool) -> Self {
        self.options.blocks_as_json = blocks_as_json;
        self
    }

    pub fn locales_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.options.locales_suffix = suffix.into();
        self
    }

    pub fn relationships_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.options.relations_suffix = suffix.into();
        self
    }

    pub fn versions_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.options.versions_suffix = suffix.into();
        self
    }

    pub fn schema_name(mut self, name: impl Into<String>) -> Self {
        self.options.schema_name = Some(name.into());
        self
    }

    pub fn after_schema_init(
        mut self,
        change: impl Fn(&mut Schema) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.options.schema_hooks.push(SchemaHook(Arc::new(change)));
        self
    }

    pub fn read_replica(mut self, url: impl Into<String>) -> Self {
        self.read_replicas.push(Url(url.into()));
        self
    }

    pub fn read_replicas_after_write_interval(mut self, interval: Duration) -> Self {
        self.read_replicas_after_write_interval = interval;
        self
    }

    pub fn create_database(mut self, create: bool) -> Self {
        self.create_database = create;
        self
    }

    pub fn extension(mut self, name: impl Into<String>) -> Self {
        self.extensions.push(name.into());
        self
    }

    pub fn operator_handler(mut self, handler: OperatorHandler) -> Self {
        self.operator_handlers.push(handler);
        self
    }
}

#[async_trait]
impl DatabaseAdapter for Postgres {
    fn name(&self) -> &str {
        "postgres"
    }

    fn default_id_type(&self) -> IdType {
        id_type(self.options.id)
    }

    fn allow_id_on_create(&self) -> bool {
        self.allow_id_on_create
    }

    async fn create_migration(
        &self,
        config: Arc<SanitizedConfig>,
        args: CreateMigration,
    ) -> Result<CreatedMigration> {
        let store = Store::new(config, self.options.clone())?;
        create(&self.migration_dir, &store, &args)
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        let mut store = Store::new(config, self.options.clone())?;
        store.allow_id_on_create = self.allow_id_on_create;
        store.set_operator_handlers(self.operator_handlers.clone())?;
        let schema = self.options.schema_name.as_deref();
        let pool = |url: &Url| Pool::new(&url.0, self.max_connections, self.idle_timeout, schema);
        let primary = pool(&self.url)?;
        if self.create_database {
            primary.create_missing_database().await?;
            primary.create_missing_schema().await?;
        }
        let replicas = self.read_replicas.iter().map(pool);
        let connections = Connections::new(
            primary,
            replicas.collect::<Result<_>>()?,
            self.read_replicas_after_write_interval,
        );
        let extensions = self.extensions.clone();
        let migrations = self.migrations.clone();
        create_extensions(&*connections.primary().await?, &extensions).await;
        check_extensions(&*connections.primary().await?, &self.operator_handlers).await?;
        Ok(Arc::new(PostgresDatabase::new(
            connections,
            store,
            extensions,
            migrations,
            self.tables_filter.clone(),
            self.transactions,
            self.bulk_operations_single_transaction,
        )))
    }
}

pub(crate) fn id_type(id: IdColumn) -> IdType {
    match id {
        IdColumn::Serial => IdType::Number,
        IdColumn::Uuid | IdColumn::UuidV7 => IdType::Text,
    }
}
