mod access;
mod change;
mod database;
mod days;
mod find;
mod indexes;
mod joins;
mod migrations;
mod names;
mod query;
mod read;
mod schema;
mod select;
mod sort;
mod values;
mod write;

use std::{fmt, path::PathBuf, sync::Arc, time::Duration};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DatabaseAdapter, Error, IdType, Result, SanitizedConfig,
    db::{CreateMigration, CreatedMigration, Migration, Migrations},
};
use mongodb::{
    Client,
    bson::doc,
    error::{Error as MongoError, TRANSIENT_TRANSACTION_ERROR},
    options::{ClientOptions, Collation, TransactionOptions},
};
use tracing::info;

use crate::{
    access::{Behavior, Storage},
    database::MongoDatabase,
    indexes::prepare,
    schema::{ModelOptions, Models},
};

pub use mongodb::options;

const LONGEST_WAIT_FOR_INDEXES: Duration = Duration::from_secs(10);

type ChangeOptions = Arc<dyn Fn(&mut ClientOptions) + Send + Sync>;

#[derive(Clone)]
pub struct MongoDb {
    url: String,
    allow_additional_keys: bool,
    allow_id_on_create: bool,
    auto_pluralization: bool,
    big_int_ids: bool,
    bulk_operations_single_transaction: bool,
    clear_instead_of_drop: bool,
    client_options: Option<ChangeOptions>,
    collation: Option<Collation>,
    ensure_indexes: bool,
    fallback_sort: bool,
    index_hints: bool,
    join_aggregations: bool,
    migration_dir: PathBuf,
    migrations: Migrations,
    transaction_options: Option<TransactionOptions>,
}

impl fmt::Debug for MongoDb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MongoDb")
    }
}

pub fn mongodb(url: impl Into<String>) -> MongoDb {
    MongoDb {
        url: url.into(),
        allow_additional_keys: false,
        allow_id_on_create: false,
        auto_pluralization: true,
        big_int_ids: false,
        bulk_operations_single_transaction: false,
        clear_instead_of_drop: false,
        client_options: None,
        collation: None,
        ensure_indexes: false,
        fallback_sort: true,
        index_hints: true,
        join_aggregations: true,
        migration_dir: "src/migrations".into(),
        migrations: Migrations {
            list: Vec::new(),
            run_on_start: false,
            push_in_development: false,
        },
        transaction_options: Some(TransactionOptions::default()),
    }
}

impl MongoDb {
    pub fn allow_additional_keys(mut self, allow: bool) -> Self {
        self.allow_additional_keys = allow;
        self
    }

    pub fn allow_id_on_create(mut self, allow: bool) -> Self {
        self.allow_id_on_create = allow;
        self
    }

    pub fn auto_pluralization(mut self, pluralize: bool) -> Self {
        self.auto_pluralization = pluralize;
        self
    }

    pub fn big_int_ids(mut self, big_int_ids: bool) -> Self {
        self.big_int_ids = big_int_ids;
        self
    }

    pub fn bulk_operations_single_transaction(mut self, single: bool) -> Self {
        self.bulk_operations_single_transaction = single;
        self
    }

    pub fn clear_instead_of_drop(mut self, clear: bool) -> Self {
        self.clear_instead_of_drop = clear;
        self
    }

    pub fn client_options(
        mut self,
        change: impl Fn(&mut ClientOptions) + Send + Sync + 'static,
    ) -> Self {
        self.client_options = Some(Arc::new(change));
        self
    }

    pub fn collation(mut self, collation: impl Into<Option<Collation>>) -> Self {
        self.collation = collation.into();
        self
    }

    pub fn ensure_indexes(mut self, ensure: bool) -> Self {
        self.ensure_indexes = ensure;
        self
    }

    pub fn fallback_sort(mut self, sort: bool) -> Self {
        self.fallback_sort = sort;
        self
    }

    pub fn index_hints(mut self, hints: bool) -> Self {
        self.index_hints = hints;
        self
    }

    pub fn join_aggregations(mut self, aggregate: bool) -> Self {
        self.join_aggregations = aggregate;
        self
    }

    pub fn migration_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.migration_dir = directory.into();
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

    pub fn transactions(mut self, transactions: bool) -> Self {
        self.transaction_options = transactions.then(TransactionOptions::default);
        self
    }

    pub fn transaction_options(mut self, options: TransactionOptions) -> Self {
        self.transaction_options = Some(options);
        self
    }

    pub fn for_cosmos_db(self) -> Self {
        self.bulk_operations_single_transaction(true)
            .join_aggregations(false)
            .transactions(false)
    }

    pub fn for_document_db(self) -> Self {
        self.bulk_operations_single_transaction(true)
            .index_hints(false)
            .join_aggregations(false)
    }

    pub fn for_firestore(self) -> Self {
        self.big_int_ids(true)
            .clear_instead_of_drop(true)
            .index_hints(false)
            .join_aggregations(false)
            .transactions(false)
    }
}

/// Whether the same work can succeed in a new transaction.
pub fn is_write_conflict(error: &Error) -> bool {
    let source = error.source.as_ref();
    let source = source.and_then(|source| source.downcast_ref::<MongoError>());
    source.is_some_and(|error| error.contains_label(TRANSIENT_TRANSACTION_ERROR))
}

fn unreachable(error: impl fmt::Display) -> Error {
    Error::internal(format!(
        "Error: cannot connect to MongoDB. Details: {error}"
    ))
}

#[async_trait]
impl DatabaseAdapter for MongoDb {
    fn name(&self) -> &str {
        "mongoose"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Text
    }

    fn allow_id_on_create(&self) -> bool {
        self.allow_id_on_create
    }

    async fn create_migration(
        &self,
        _config: Arc<SanitizedConfig>,
        args: CreateMigration,
    ) -> Result<CreatedMigration> {
        migrations::create(&self.migration_dir, &args)
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        let _ = rustls_graviola::default_provider().install_default();
        let mut options = ClientOptions::parse(&self.url).await.map_err(unreachable)?;
        if let Some(change) = &self.client_options {
            change(&mut options);
        }
        let has_replica_set = options.repl_set_name.is_some();
        let client = Client::with_options(options).map_err(unreachable)?;
        let database = client.default_database();
        let database = database.unwrap_or_else(|| client.database("test"));
        database
            .run_command(doc! { "ping": 1 })
            .await
            .map_err(unreachable)?;
        let models = Models::new(
            &config,
            ModelOptions {
                pluralizes: self.auto_pluralization,
                uses_big_int_ids: self.big_int_ids,
            },
        )?;
        let storage = Arc::new(Storage {
            database,
            config,
            models,
            behavior: Behavior {
                allows_additional_keys: self.allow_additional_keys,
                allows_id_on_create: self.allow_id_on_create,
                clears_instead_of_drop: self.clear_instead_of_drop,
                collation: self.collation.clone(),
                disables_fallback_sort: !self.fallback_sort,
                disables_index_hints: !self.index_hints,
                joins_by_queries: !self.join_aggregations,
            },
        });
        let mut preparing = tokio::spawn(prepare(storage.clone()));
        if self.ensure_indexes {
            preparing.await??;
        } else {
            match tokio::time::timeout(LONGEST_WAIT_FOR_INDEXES, &mut preparing).await {
                Ok(done) => {
                    let _ = done?;
                }
                Err(_) => info!("The indexes in MongoDB are still being created."),
            }
        }
        Ok(Arc::new(MongoDatabase {
            client,
            storage,
            migrations: self.migrations.clone(),
            transactions: self.transaction_options.clone().filter(|_| has_replica_set),
            sessions: Default::default(),
            has_single_transaction: self.bulk_operations_single_transaction,
        }))
    }
}
