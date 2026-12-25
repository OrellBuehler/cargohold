mod database;
mod pool;
mod query;
mod schema;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, IdType, Result, SanitizedConfig,
    db::{DbContext, PushSchema},
};
use cargohold_sql::Schema;

use crate::{database::PostgresDatabase, pool::Pool};

#[derive(Clone, Debug)]
pub struct Postgres {
    url: Url,
    max_connections: usize,
    push: Option<PushSchema>,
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
        push: None,
    }
}

impl Postgres {
    pub fn max_connections(mut self, max_connections: usize) -> Self {
        self.max_connections = max_connections;
        self
    }

    pub fn push(mut self, push: PushSchema) -> Self {
        self.push = Some(push);
        self
    }
}

#[async_trait]
impl DatabaseAdapter for Postgres {
    fn name(&self) -> &str {
        "postgres"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Number
    }

    fn allow_id_on_create(&self) -> bool {
        false
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        let database = PostgresDatabase::new(
            Pool::connect(&self.url.0, self.max_connections).await?,
            Schema::new(&config)?,
        );
        if let Some(push) = self.push {
            database.push_schema(&DbContext::default(), push).await?;
        }
        Ok(Arc::new(database))
    }
}
