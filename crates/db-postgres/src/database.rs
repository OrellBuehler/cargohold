use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DistinctPage, Document, Error, IdType, Page, Result, TotalDocs, TransactionId, Value,
    db::{self, DbContext, Migrations, PoolStatus},
};
use cargohold_migrate::{TablesFilter, migrate_predefined, push, quote};
use cargohold_sql::{Context, Failure, Rows, Sql, Store, value_text};

use crate::{
    connections::Connections,
    handlers::create_extensions,
    id_type,
    pool::{Connection, lock},
};

pub(crate) struct PostgresDatabase {
    connections: Connections,
    store: Store,
    extensions: Vec<String>,
    migrations: Migrations,
    tables_filter: TablesFilter,
    has_transactions: bool,
    has_single_transaction: bool,
    transactions: Mutex<HashMap<TransactionId, Arc<Connection>>>,
    next_transaction: AtomicU64,
}

struct Session {
    connection: Arc<Connection>,
    in_transaction: bool,
}

#[async_trait]
impl cargohold_sql::Connection for Session {
    fn in_transaction(&self) -> bool {
        self.in_transaction
    }

    async fn run(&self, statements: Vec<Sql>) -> Result<Vec<Rows>, Failure> {
        self.connection.run(statements, self.in_transaction).await
    }
}

impl PostgresDatabase {
    pub fn new(
        connections: Connections,
        store: Store,
        extensions: Vec<String>,
        migrations: Migrations,
        tables_filter: TablesFilter,
        has_transactions: bool,
        has_single_transaction: bool,
    ) -> Self {
        Self {
            connections,
            store,
            extensions,
            migrations,
            tables_filter,
            has_transactions,
            has_single_transaction,
            transactions: Mutex::default(),
            next_transaction: AtomicU64::new(1),
        }
    }

    async fn open(&self, ctx: &DbContext, is_read: bool) -> Result<Session> {
        let id = ctx.transaction.as_ref();
        let open = id.and_then(|id| lock(&self.transactions).get(id).cloned());
        Ok(match open {
            None if id.is_some_and(TransactionId::is_lost) => {
                return Err(Error::lost_transaction());
            }
            Some(connection) => Session {
                connection,
                in_transaction: true,
            },
            None => Session {
                connection: Arc::new(if is_read {
                    self.connections.reader().await?
                } else {
                    self.connections.primary().await?
                }),
                in_transaction: false,
            },
        })
    }

    async fn session(&self, ctx: &DbContext) -> Result<Session> {
        self.open(ctx, false).await
    }

    fn schema_name(&self) -> &str {
        let options = &self.store.schema.options;
        options.schema_name.as_deref().unwrap_or("public")
    }

    async fn end_transaction(&self, id: &TransactionId, statement: &str) -> Result<()> {
        let connection = lock(&self.transactions).remove(id);
        if connection.is_none() && statement == "commit" {
            return Err(Error::lost_transaction());
        }
        if let Some(connection) = connection
            && connection.is_open()
        {
            let failure = connection.failure().filter(|_| statement == "commit");
            let statement = if failure.is_some() {
                "rollback"
            } else {
                statement
            };
            connection.run(vec![statement.into()], false).await?;
            if let Some(failure) = failure {
                return Err(Error::internal(format!(
                    "Nothing was saved, because a statement in the transaction failed: {failure}"
                )));
            }
        }
        self.connections.written();
        Ok(())
    }
}

macro_rules! stored {
    ($($kind:ident $method:ident($args:ident) -> $output:ty;)+) => {
        #[async_trait]
        impl Database for PostgresDatabase {
            fn name(&self) -> &str {
                "postgres"
            }

            fn default_id_type(&self) -> IdType {
                id_type(self.store.schema.options.id)
            }

            fn allow_id_on_create(&self) -> bool {
                self.store.allow_id_on_create
            }

            fn bulk_operations_single_transaction(&self) -> bool {
                self.has_single_transaction
            }

            fn migrations(&self) -> &Migrations {
                &self.migrations
            }

            async fn has_migrations_table(&self, ctx: &DbContext) -> Result<bool> {
                let session = self.session(ctx).await?;
                let sql = "select to_regclass($1) is not null as found";
                let table = format!("{}.payload_migrations", quote(self.schema_name()));
                let args = db::Execute::new(sql).params([table]);
                let rows = execute(&session, args).await?;
                Ok(rows.first().and_then(|row| row.get("found")) == Some(&Value::Bool(true)))
            }

            fn pool(&self) -> Option<PoolStatus> {
                Some(self.connections.status())
            }

            async fn disconnect(&self) -> Result<()> {
                self.connections.close();
                Ok(())
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                if !self.has_transactions {
                    return Ok(None);
                }
                let connection = self.connections.primary().await?;
                let number = self.next_transaction.fetch_add(1, Ordering::Relaxed);
                let id = TransactionId::from(number.to_string());
                lock(&self.transactions).insert(id.clone(), Arc::new(connection));
                Ok(Some(id))
            }

            async fn commit_transaction(&self, id: &TransactionId) -> Result<()> {
                self.end_transaction(id, "commit").await
            }

            async fn rollback_transaction(&self, id: &TransactionId) -> Result<()> {
                self.end_transaction(id, "rollback").await
            }

            fn abandon_transaction(&self, id: &TransactionId) {
                lock(&self.transactions).remove(id);
            }

            $(async fn $method(&self, ctx: &DbContext, args: db::$args) -> Result<$output> {
                let is_read = stringify!($kind) == "read";
                let session = self.open(ctx, is_read).await?;
                let context = Context {
                    connection: &session,
                    i18n: &ctx.i18n,
                };
                let result = self.store.$method(context, args).await;
                if !is_read {
                    self.connections.written();
                }
                result
            })+

            async fn find_document_locks(&self, ctx: &DbContext, args: db::Find) -> Result<Page> {
                self.find(ctx, args).await
            }

            async fn batch(&self, ctx: &DbContext, args: db::Batch) -> Result<Vec<db::BatchResult>> {
                let session = self.session(ctx).await?;
                let context = Context {
                    connection: &session,
                    i18n: &ctx.i18n,
                };
                let results = self.store.batch(context, args).await;
                self.connections.written();
                Ok(results)
            }

            async fn execute(&self, ctx: &DbContext, args: db::Execute) -> Result<Vec<Document>> {
                let session = self.session(ctx).await?;
                let result = execute(&session, args).await;
                self.connections.written();
                result
            }

            async fn query(&self, ctx: &DbContext, args: db::Query) -> Result<db::QueryResult> {
                let session = self.session(ctx).await?;
                let result = query(&session, &args).await;
                self.connections.written();
                result
            }

            async fn execute_script(&self, ctx: &DbContext, args: db::ExecuteScript) -> Result<()> {
                let session = self.session(ctx).await?;
                let result = script(&session, &args.sql).await;
                self.connections.written();
                result
            }

            async fn predefined_migration(
                &self,
                ctx: &DbContext,
                migration: db::PredefinedMigration,
            ) -> Result<()> {
                let session = self.session(ctx).await?;
                let context = Context {
                    connection: &session,
                    i18n: &ctx.i18n,
                };
                migrate_predefined(self, ctx, &self.store, context, migration).await
            }

            async fn drop_database(&self, ctx: &DbContext, _args: db::DropDatabase) -> Result<()> {
                let session = self.session(ctx).await?;
                let schema = quote(self.schema_name());
                let sql = format!("drop schema if exists {schema} cascade;\ncreate schema {schema};");
                script(&session, &sql).await?;
                create_extensions(&session.connection, &self.extensions).await;
                Ok(())
            }

            async fn reset(&self, ctx: &DbContext, _args: db::Reset) -> Result<()> {
                let session = self.session(ctx).await?;
                let schema = quote(self.schema_name());
                let tables = self.store.schema.tables.keys();
                let tables = tables.map(|name| format!("{schema}.{}", quote(name)));
                let tables: Vec<_> = tables.collect();
                if !tables.is_empty() {
                    let sql = format!("truncate {} restart identity cascade", tables.join(", "));
                    session.connection.run_script(&sql).await?;
                }
                Ok(())
            }

            async fn push_schema(&self, ctx: &DbContext, args: db::PushSchema) -> Result<db::PushedSchema> {
                if args.drop_database {
                    self.drop_database(ctx, db::DropDatabase).await?;
                }
                push(self, ctx, &self.store.schema, &self.tables_filter, &args).await
            }
        }
    };
}

stored! {
    write create(Create) -> Document;
    read find(Find) -> Page;
    read find_one(FindOne) -> Option<Document>;
    read find_distinct(FindDistinct) -> DistinctPage;
    read query_drafts(Find) -> Page;
    read count(Count) -> TotalDocs;
    write update_one(UpdateOne) -> Option<Document>;
    write update_many(UpdateMany) -> Option<Vec<Document>>;
    write upsert(Upsert) -> Document;
    write delete_one(DeleteOne) -> Option<Document>;
    write delete_many(DeleteMany) -> ();
    write copy(Copy) -> Document;
    write create_version(CreateVersion) -> Document;
    read find_versions(Find) -> Page;
    read count_versions(Count) -> TotalDocs;
    write update_version(UpdateVersion) -> Option<Document>;
    write delete_versions(DeleteVersions) -> ();
    read find_global(FindGlobal) -> Option<Document>;
    write create_global(CreateGlobal) -> Document;
    write update_global(UpdateGlobal) -> Document;
    write create_global_version(CreateGlobalVersion) -> Document;
    read find_global_versions(FindGlobalVersions) -> Page;
    read count_global_versions(CountGlobalVersions) -> TotalDocs;
    write update_global_version(UpdateGlobalVersion) -> Option<Document>;
    write delete_global_versions(DeleteGlobalVersions) -> ();
    write update_jobs(UpdateJobs) -> Option<Vec<Document>>;
}

async fn query(session: &Session, args: &db::Query) -> Result<db::QueryResult> {
    let connection = &session.connection;
    connection.run(Vec::new(), session.in_transaction).await?;
    connection.run_query(args).await
}

async fn script(session: &Session, sql: &str) -> Result<()> {
    let connection = &session.connection;
    connection.run(Vec::new(), session.in_transaction).await?;
    connection.run_script(sql).await
}

async fn execute(session: &Session, args: db::Execute) -> Result<Vec<Document>> {
    let statement = args.statement.trim().trim_end_matches(';');
    let lower = statement.to_ascii_lowercase();
    let has_rows = ["select", "with", "values", "table"]
        .iter()
        .any(|word| lower.starts_with(word))
        || lower.contains("returning");
    let text = if has_rows {
        format!("with result as ({statement}) select row_to_json(result) from result")
    } else {
        statement.into()
    };
    let binds = args.params.iter().map(value_text).collect();
    let sql = Sql::numbered(text, binds);
    let rows = cargohold_sql::Connection::run(session, vec![sql]).await?;
    let rows = rows.into_iter().flatten().filter_map(|row| match row {
        Value::Object(row) => Some(row),
        _ => None,
    });
    Ok(rows.collect())
}
