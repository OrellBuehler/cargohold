use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use async_trait::async_trait;
use cargohold_contracts::{
    Database, Document, IdType, Page, PageInfo, Result, TotalDocs, TransactionId, Value, Where,
    db::{Count, Create, DbContext, DeleteMany, DeleteOne, Find, FindOne, PushSchema, Reset},
    now_iso,
};
use cargohold_sql::{ColumnType, Schema, Table};
use tokio_postgres::Row;

use crate::{
    pool::{Connection, Pool, lock},
    query::{Query, document},
    schema::{create_missing_tables, quote},
};

pub(crate) struct PostgresDatabase {
    pool: Pool,
    schema: Schema,
    transactions: Mutex<HashMap<TransactionId, Arc<Connection>>>,
    next_transaction: AtomicU64,
}

impl PostgresDatabase {
    pub fn new(pool: Pool, schema: Schema) -> Self {
        Self {
            pool,
            schema,
            transactions: Mutex::default(),
            next_transaction: AtomicU64::new(1),
        }
    }

    async fn connection(&self, ctx: &DbContext) -> Result<Arc<Connection>> {
        let open = ctx
            .transaction
            .as_ref()
            .and_then(|id| lock(&self.transactions).get(id).cloned());
        match open {
            Some(connection) => Ok(connection),
            None => Ok(Arc::new(self.pool.get().await?)),
        }
    }

    async fn query(&self, ctx: &DbContext, sql: &str, query: &Query<'_>) -> Result<Vec<Row>> {
        let connection = self.connection(ctx).await?;
        Ok(connection.query_typed(sql, &query.parameters()).await?)
    }

    async fn count_rows(&self, ctx: &DbContext, table: &Table, filter: &Where) -> Result<i64> {
        let mut query = Query::new(table);
        let filter = query.filter(filter)?;
        let sql = format!("select count(*) from {}{filter}", quote(&table.name));
        let rows = self.query(ctx, &sql, &query).await?;
        Ok(rows[0].try_get(0)?)
    }

    async fn end_transaction(&self, id: &TransactionId, statement: &str) -> Result<()> {
        let connection = lock(&self.transactions).remove(id);
        let Some(connection) = connection else {
            return Ok(());
        };
        let result = connection.batch_execute(statement).await;
        if result.is_err()
            && let Ok(connection) = Arc::try_unwrap(connection)
        {
            connection.discard();
        }
        Ok(result?)
    }
}

#[async_trait]
impl Database for PostgresDatabase {
    fn name(&self) -> &str {
        "postgres"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Number
    }

    async fn disconnect(&self) -> Result<()> {
        self.pool.close();
        Ok(())
    }

    async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
        let connection = self.pool.get().await?;
        connection.batch_execute("begin").await?;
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

    async fn create(&self, ctx: &DbContext, args: Create) -> Result<Document> {
        let table = self.schema.table(&args.collection)?;
        let mut data = args.data;
        if table.column("createdAt").is_some() && data.get("createdAt").is_none_or(Value::is_null) {
            data.insert("createdAt".into(), now_iso().into());
        }
        if table.column("updatedAt").is_some() {
            match data.get("updatedAt") {
                None => data.insert("updatedAt".into(), now_iso().into()),
                Some(Value::Null) => data.shift_remove("updatedAt"),
                Some(_) => None,
            };
        }
        if let Some(id) = args.custom_id {
            data.insert("id".into(), id.into());
        } else if table.id().column_type == ColumnType::Serial {
            data.shift_remove("id");
        }
        let mut insert = Query::new(table);
        let sql = insert.insert(table.values(&data)?);
        let connection = self.connection(ctx).await?;
        let rows = connection.query_typed(&sql, &insert.parameters()).await?;
        let mut select = Query::new(table);
        let sql = select.by_id(rows[0].try_get(0)?);
        let rows = connection.query_typed(&sql, &select.parameters()).await?;
        document(table, &rows[0])
    }

    async fn find(&self, ctx: &DbContext, args: Find) -> Result<Page> {
        let table = self.schema.table(&args.collection)?;
        let limit = args.limit.filter(|limit| *limit > 0);
        let page = args.page.unwrap_or(1).max(1);
        let mut query = Query::new(table);
        let mut sql = query.select();
        sql += &query.filter(&args.filter)?;
        sql += &query.order(args.sort.as_ref());
        if let Some(limit) = limit {
            sql += &format!(" limit {limit} offset {}", (page - 1).saturating_mul(limit));
        }
        let rows = self.query(ctx, &sql, &query).await?;
        let docs = rows
            .iter()
            .map(|row| document(table, row))
            .collect::<Result<Vec<_>>>()?;
        let info = match limit {
            Some(limit) if args.pagination => {
                let total = self.count_rows(ctx, table, &args.filter).await?;
                PageInfo::new(total, limit, page)
            }
            _ => PageInfo::unpaged(docs.len() as i64, args.limit.unwrap_or(0), page),
        };
        Ok(Page { docs, info })
    }

    async fn find_one(&self, ctx: &DbContext, args: FindOne) -> Result<Option<Document>> {
        let find = Find {
            filter: args.filter,
            ..Find::new(args.collection).limit(1).pagination(false)
        };
        Ok(self.find(ctx, find).await?.docs.into_iter().next())
    }

    async fn count(&self, ctx: &DbContext, args: Count) -> Result<TotalDocs> {
        let table = self.schema.table(&args.collection)?;
        Ok(TotalDocs {
            total_docs: self.count_rows(ctx, table, &args.filter).await?,
        })
    }

    async fn delete_one(&self, ctx: &DbContext, args: DeleteOne) -> Result<Option<Document>> {
        let table = self.schema.table(&args.collection)?;
        let mut query = Query::new(table);
        let filter = query.filter(&args.filter)?;
        let name = quote(&table.name);
        let sql = format!(
            "delete from {name} where \"id\" in (select \"id\" from {name}{filter} limit 1) returning {}",
            query.columns()
        );
        let rows = self.query(ctx, &sql, &query).await?;
        rows.first().map(|row| document(table, row)).transpose()
    }

    async fn delete_many(&self, ctx: &DbContext, args: DeleteMany) -> Result<()> {
        let table = self.schema.table(&args.collection)?;
        let mut query = Query::new(table);
        let filter = query.filter(&args.filter)?;
        let sql = format!("delete from {}{filter}", quote(&table.name));
        self.query(ctx, &sql, &query).await?;
        Ok(())
    }

    async fn reset(&self, ctx: &DbContext, _args: Reset) -> Result<()> {
        let tables: Vec<_> = self
            .schema
            .tables
            .values()
            .map(|table| quote(&table.name))
            .collect();
        if !tables.is_empty() {
            let sql = format!("truncate {} restart identity cascade", tables.join(", "));
            self.connection(ctx).await?.batch_execute(&sql).await?;
        }
        Ok(())
    }

    async fn push_schema(&self, ctx: &DbContext, args: PushSchema) -> Result<()> {
        let connection = self.connection(ctx).await?;
        if args.drop_database {
            connection
                .batch_execute("drop schema if exists public cascade; create schema public")
                .await?;
        }
        let existing = connection
            .query(
                "select tablename::text from pg_tables where schemaname = 'public'",
                &[],
            )
            .await?
            .iter()
            .map(|row| row.try_get(0))
            .collect::<Result<Vec<String>, _>>()?;
        let sql = create_missing_tables(&self.schema, &existing);
        connection.batch_execute(&sql).await?;
        if !self.schema.unstored.is_empty() {
            eprintln!("Not stored yet: {}", self.schema.unstored.join(", "));
        }
        Ok(())
    }
}
