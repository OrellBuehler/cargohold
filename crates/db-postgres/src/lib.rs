mod database;
mod handlers;
mod pool;
mod tls;
mod url;

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, IdType, Result, SanitizedConfig,
    db::{CreateMigration, CreatedMigration, Migration, Migrations},
};
use cargohold_migrate::{TablesFilter, create};
use cargohold_sql::{Dialect, Options, Store};

use crate::{
    database::PostgresDatabase,
    handlers::{check_extensions, create_extensions},
    pool::Pool,
};

pub use cargohold_sql::{Comparison, IdColumn, Operand, OperatorHandler, Sql};
pub use handlers::postgres_unaccent;

#[derive(Clone, Debug)]
pub struct Postgres {
    url: Url,
    max_connections: usize,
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
        let pool = Pool::connect(&self.url.0, self.max_connections).await?;
        create_extensions(&*pool.get().await?, &self.extensions).await;
        check_extensions(&*pool.get().await?, &self.operator_handlers).await?;
        let extensions = self.extensions.clone();
        let migrations = self.migrations.clone();
        let filter = self.tables_filter.clone();
        Ok(Arc::new(PostgresDatabase::new(
            pool, store, extensions, migrations, filter,
        )))
    }
}

pub(crate) fn id_type(id: IdColumn) -> IdType {
    match id {
        IdColumn::Serial => IdType::Number,
        IdColumn::Uuid | IdColumn::UuidV7 => IdType::Text,
    }
}
