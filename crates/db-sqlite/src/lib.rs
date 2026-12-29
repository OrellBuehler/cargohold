mod database;
mod engine;

use std::{path::PathBuf, sync::Arc, time::Duration};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, IdType, Result, SanitizedConfig,
    db::{CreateMigration, CreatedMigration, Migration, Migrations},
};
use cargohold_migrate::{TablesFilter, create};
use cargohold_sql::{Dialect, IdColumn, Options, Schema, SchemaHook, Store};

use crate::database::SqliteDatabase;

pub use engine::{Connection, Engine, Statement};

#[derive(Clone, Debug)]
pub struct Sqlite {
    url: String,
    busy_timeout: Duration,
    transactions: bool,
    bulk_operations_single_transaction: bool,
    migrations: Migrations,
    migration_dir: PathBuf,
    tables_filter: TablesFilter,
    allow_id_on_create: bool,
    options: Options,
}

pub fn sqlite(url: impl Into<String>) -> Sqlite {
    Sqlite {
        url: url.into(),
        busy_timeout: Duration::from_secs(10),
        transactions: false,
        bulk_operations_single_transaction: false,
        migrations: Migrations {
            list: Vec::new(),
            run_on_start: false,
            push_in_development: true,
        },
        migration_dir: "src/migrations".into(),
        tables_filter: TablesFilter::default(),
        allow_id_on_create: false,
        options: Options::new(Dialect::Sqlite),
    }
}

impl Sqlite {
    pub fn busy_timeout(mut self, timeout: Duration) -> Self {
        self.busy_timeout = timeout;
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

    pub fn auto_increment(mut self, auto_increment: bool) -> Self {
        self.options.auto_increment = auto_increment;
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

    pub fn after_schema_init(
        mut self,
        change: impl Fn(&mut Schema) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.options.schema_hooks.push(SchemaHook(Arc::new(change)));
        self
    }
}

#[async_trait]
impl DatabaseAdapter for Sqlite {
    fn name(&self) -> &str {
        "sqlite"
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
        Ok(Arc::new(SqliteDatabase::new(
            Engine::open(&self.url, self.busy_timeout).await?,
            store,
            self.migrations.clone(),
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
