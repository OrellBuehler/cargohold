use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DistinctPage, Document, IdType, Page, Result, TotalDocs, TransactionId, Value,
    db::{self, DbContext, Migrations},
};
use cargohold_migrate::{TablesFilter, migrate_predefined, push, quote};
use cargohold_sql::{Context, Failure, Rows, Sql, Store, value_text};

use crate::{
    handlers::create_extensions,
    id_type,
    pool::{Connection, Pool, failure, lock},
};

pub(crate) struct PostgresDatabase {
    pool: Pool,
    store: Store,
    extensions: Vec<String>,
    migrations: Migrations,
    tables_filter: TablesFilter,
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
        pool: Pool,
        store: Store,
        extensions: Vec<String>,
        migrations: Migrations,
        tables_filter: TablesFilter,
    ) -> Self {
        Self {
            pool,
            store,
            extensions,
            migrations,
            tables_filter,
            transactions: Mutex::default(),
            next_transaction: AtomicU64::new(1),
        }
    }

    async fn session(&self, ctx: &DbContext) -> Result<Session> {
        let open = ctx
            .transaction
            .as_ref()
            .and_then(|id| lock(&self.transactions).get(id).cloned());
        Ok(match open {
            Some(connection) => Session {
                connection,
                in_transaction: true,
            },
            None => Session {
                connection: Arc::new(self.pool.get().await?),
                in_transaction: false,
            },
        })
    }

    async fn end_transaction(&self, id: &TransactionId, statement: &str) -> Result<()> {
        let connection = lock(&self.transactions).remove(id);
        if let Some(connection) = connection
            && connection.is_open()
        {
            connection.run(vec![statement.into()], false).await?;
        }
        Ok(())
    }
}

macro_rules! stored {
    ($($method:ident($args:ident) -> $output:ty;)+) => {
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

            fn migrations(&self) -> &Migrations {
                &self.migrations
            }

            async fn has_migrations_table(&self, ctx: &DbContext) -> Result<bool> {
                let session = self.session(ctx).await?;
                let sql = "select to_regclass('public.payload_migrations') is not null as found";
                let rows = execute(&session, db::Execute::new(sql)).await?;
                Ok(rows.first().and_then(|row| row.get("found")) == Some(&Value::Bool(true)))
            }

            async fn disconnect(&self) -> Result<()> {
                self.pool.close();
                Ok(())
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                let connection = self.pool.get().await?;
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

            $(async fn $method(&self, ctx: &DbContext, args: db::$args) -> Result<$output> {
                let session = self.session(ctx).await?;
                let context = Context {
                    connection: &session,
                    i18n: &ctx.i18n,
                };
                self.store.$method(context, args).await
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
                Ok(self.store.batch(context, args).await)
            }

            async fn execute(&self, ctx: &DbContext, args: db::Execute) -> Result<Vec<Document>> {
                let session = self.session(ctx).await?;
                execute(&session, args).await
            }

            async fn execute_script(&self, ctx: &DbContext, args: db::ExecuteScript) -> Result<()> {
                let session = self.session(ctx).await?;
                script(&session, &args.sql).await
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
                script(&session, "drop schema if exists public cascade;\ncreate schema public;").await?;
                create_extensions(&session.connection, &self.extensions).await;
                Ok(())
            }

            async fn reset(&self, ctx: &DbContext, _args: db::Reset) -> Result<()> {
                let session = self.session(ctx).await?;
                let tables = self.store.schema.tables.keys().map(|name| quote(name));
                let tables: Vec<_> = tables.collect();
                if !tables.is_empty() {
                    let sql = format!("truncate {} restart identity cascade", tables.join(", "));
                    session.connection.batch_execute(&sql).await?;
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
    create(Create) -> Document;
    find(Find) -> Page;
    find_one(FindOne) -> Option<Document>;
    find_distinct(FindDistinct) -> DistinctPage;
    query_drafts(Find) -> Page;
    count(Count) -> TotalDocs;
    update_one(UpdateOne) -> Option<Document>;
    update_many(UpdateMany) -> Option<Vec<Document>>;
    upsert(Upsert) -> Document;
    delete_one(DeleteOne) -> Option<Document>;
    delete_many(DeleteMany) -> ();
    copy(Copy) -> Document;
    create_version(CreateVersion) -> Document;
    find_versions(Find) -> Page;
    count_versions(Count) -> TotalDocs;
    update_version(UpdateVersion) -> Option<Document>;
    delete_versions(DeleteVersions) -> ();
    find_global(FindGlobal) -> Option<Document>;
    create_global(CreateGlobal) -> Document;
    update_global(UpdateGlobal) -> Document;
    create_global_version(CreateGlobalVersion) -> Document;
    find_global_versions(FindGlobalVersions) -> Page;
    count_global_versions(CountGlobalVersions) -> TotalDocs;
    update_global_version(UpdateGlobalVersion) -> Option<Document>;
    delete_global_versions(DeleteGlobalVersions) -> ();
    update_jobs(UpdateJobs) -> Option<Vec<Document>>;
}

async fn script(session: &Session, sql: &str) -> Result<()> {
    let connection = &session.connection;
    connection.run(Vec::new(), session.in_transaction).await?;
    let result = connection.batch_execute(sql).await;
    result.map_err(|error| failure(error).error)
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
