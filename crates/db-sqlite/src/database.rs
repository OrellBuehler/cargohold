use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, DistinctPage, Document, DocumentExt, Error, IdType, Page, Result, TotalDocs,
    TransactionId,
    db::{self, DbContext, Migrations, PoolStatus},
};
use cargohold_migrate::{
    TablesFilter,
    sqlite::{migrate_predefined, push},
};
use cargohold_sql::{Context, Failure, Rows, Sql, Store};

use crate::{
    engine::{Connection, Engine, Statement, lock},
    id_type,
};

const WITHOUT_KEYS: &str = "PRAGMA foreign_keys=OFF;";

pub(crate) struct SqliteDatabase {
    engine: Engine,
    store: Store,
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
        let statements = statements.iter().map(|sql| {
            let (text, binds) = sql.render_sqlite();
            Statement::new(text, binds)
        });
        self.connection
            .run(statements.collect(), self.in_transaction)
            .await
    }
}

impl SqliteDatabase {
    pub fn new(
        engine: Engine,
        store: Store,
        migrations: Migrations,
        tables_filter: TablesFilter,
        has_transactions: bool,
        has_single_transaction: bool,
    ) -> Self {
        Self {
            engine,
            store,
            migrations,
            tables_filter,
            has_transactions,
            has_single_transaction,
            transactions: Mutex::default(),
            next_transaction: AtomicU64::new(1),
        }
    }

    async fn session(&self, ctx: &DbContext) -> Result<Session> {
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
                connection: Arc::new(self.engine.get().await?),
                in_transaction: false,
            },
        })
    }

    async fn begin(&self) -> Result<TransactionId> {
        let connection = self.engine.get().await?;
        let number = self.next_transaction.fetch_add(1, Ordering::Relaxed);
        let id = TransactionId::from(number.to_string());
        lock(&self.transactions).insert(id.clone(), Arc::new(connection));
        Ok(id)
    }

    fn take(&self, id: &TransactionId) -> Option<Arc<Connection>> {
        lock(&self.transactions).remove(id)
    }
}

macro_rules! stored {
    ($($method:ident($args:ident) -> $output:ty;)+) => {
        #[async_trait]
        impl Database for SqliteDatabase {
            fn name(&self) -> &str {
                "sqlite"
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
                let sql = "select name from sqlite_master \
                           where type = 'table' and name = 'payload_migrations'";
                Ok(!execute(&session, db::Execute::new(sql)).await?.is_empty())
            }

            fn pool(&self) -> Option<PoolStatus> {
                Some(self.engine.status())
            }

            async fn disconnect(&self) -> Result<()> {
                self.engine.close().await
            }

            async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
                match self.has_transactions {
                    true => self.begin().await.map(Some),
                    false => Ok(None),
                }
            }

            async fn commit_transaction(&self, id: &TransactionId) -> Result<()> {
                match self.take(id) {
                    Some(connection) => connection.commit().await,
                    None => Err(Error::lost_transaction()),
                }
            }

            async fn rollback_transaction(&self, id: &TransactionId) -> Result<()> {
                match self.take(id) {
                    Some(connection) => connection.rollback().await,
                    None => Ok(()),
                }
            }

            fn abandon_transaction(&self, id: &TransactionId) {
                self.take(id);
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
                execute(&self.session(ctx).await?, args).await
            }

            async fn execute_script(&self, ctx: &DbContext, args: db::ExecuteScript) -> Result<()> {
                script(&self.session(ctx).await?, args.sql).await
            }

            async fn predefined_migration(
                &self,
                ctx: &DbContext,
                migration: db::PredefinedMigration,
            ) -> Result<()> {
                let session = self.session(ctx).await?;
                if !session.in_transaction {
                    drop(session);
                    let id = self.begin().await?;
                    let within = DbContext {
                        transaction: Some(id.clone()),
                        ..ctx.clone()
                    };
                    return match self.predefined_migration(&within, migration).await {
                        Ok(()) => self.commit_transaction(&id).await,
                        Err(error) => {
                            self.rollback_transaction(&id).await?;
                            Err(error)
                        }
                    };
                }
                let context = Context {
                    connection: &session,
                    i18n: &ctx.i18n,
                };
                migrate_predefined(self, ctx, &self.store, context, migration).await
            }

            async fn drop_database(&self, ctx: &DbContext, _args: db::DropDatabase) -> Result<()> {
                let session = self.session(ctx).await?;
                let sql = "select type, name from sqlite_master where type in ('table', 'view') \
                           and name not like 'sqlite\\_%' escape '\\' \
                           and name not like '\\_\\_turso\\_internal\\_%' escape '\\'";
                let entries = execute(&session, db::Execute::new(sql)).await?;
                let mut statements = vec![WITHOUT_KEYS.to_string()];
                statements.extend(entries.iter().map(|entry| {
                    let text = |name| entry.text(name).unwrap_or_default();
                    format!("DROP {} {};", text("type"), quote(text("name")))
                }));
                script(&session, statements.join("\n")).await
            }

            async fn reset(&self, ctx: &DbContext, _args: db::Reset) -> Result<()> {
                let session = self.session(ctx).await?;
                let mut statements = vec![WITHOUT_KEYS.to_string()];
                let tables = self.store.schema.tables.keys();
                statements.extend(tables.map(|table| format!("DELETE FROM {};", quote(table))));
                if self.store.schema.options.auto_increment {
                    statements.push("DELETE FROM sqlite_sequence;".into());
                }
                script(&session, statements.join("\n")).await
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

fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

async fn script(session: &Session, sql: String) -> Result<()> {
    let connection = &session.connection;
    Ok(connection.run_script(sql, session.in_transaction).await?)
}

async fn execute(session: &Session, args: db::Execute) -> Result<Vec<Document>> {
    let text = match args.params.as_slice() {
        [] => args.statement,
        _ => numbered(&args.statement),
    };
    let statement = Statement::typed(text, &args.params);
    let connection = &session.connection;
    Ok(connection
        .execute(statement, session.in_transaction)
        .await?)
}

fn numbered(statement: &str) -> String {
    let mut text = String::with_capacity(statement.len());
    let mut letters = statement.chars().peekable();
    while let Some(letter) = letters.next() {
        let is_bind = letter == '$' && letters.peek().is_some_and(char::is_ascii_digit);
        text.push(if is_bind { '?' } else { letter });
    }
    text
}
