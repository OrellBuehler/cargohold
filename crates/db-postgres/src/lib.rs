mod database;
mod pool;
mod schema;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, IdType, Result, SanitizedConfig,
    db::{Migration, Migrations},
};
pub use cargohold_sql::IdColumn;
use cargohold_sql::{Dialect, Options, Store};

use crate::{database::PostgresDatabase, pool::Pool};

#[derive(Clone, Debug)]
pub struct Postgres {
    url: Url,
    max_connections: usize,
    migrations: Migrations,
    allow_id_on_create: bool,
    options: Options,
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
        allow_id_on_create: false,
        options: Options::new(Dialect::Postgres),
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

    pub fn migrations(mut self, list: Vec<Migration>) -> Self {
        self.migrations.list = list;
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

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        let mut store = Store::new(config, self.options.clone())?;
        store.allow_id_on_create = self.allow_id_on_create;
        let pool = Pool::connect(&self.url.0, self.max_connections).await?;
        let migrations = self.migrations.clone();
        Ok(Arc::new(PostgresDatabase::new(pool, store, migrations)))
    }
}

pub(crate) fn id_type(id: IdColumn) -> IdType {
    match id {
        IdColumn::Serial => IdType::Number,
        IdColumn::Uuid | IdColumn::UuidV7 => IdType::Text,
    }
}
