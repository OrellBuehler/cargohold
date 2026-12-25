use cargohold_contracts::{Error, Operator, Result};
use cargohold_sql::{ColumnKind, Comparison, Operand, OperatorHandler, Sql, missing_extension};
use tokio_postgres::Client;
use tracing::error;

use crate::schema::quote;

pub fn postgres_unaccent() -> OperatorHandler {
    let unaccent = |operand: Sql| {
        let mut sql = Sql::from("unaccent(");
        sql.append(operand).push(")");
        sql
    };
    let transform = move |comparison: &Comparison<'_>| {
        let (column, value) = (comparison.column.clone(), comparison.value.clone());
        if *comparison.kind == ColumnKind::Uuid {
            (column, value)
        } else {
            (unaccent(column), Operand::Sql(unaccent(value.sql())))
        }
    };
    let operators = [Operator::Contains, Operator::Like, Operator::NotLike];
    OperatorHandler::transform("postgres-unaccent", operators, transform)
        .field_types(["text", "textarea"])
        .required_extensions(["unaccent"])
}

pub(crate) async fn create_extensions(client: &Client, extensions: &[String]) -> Result<()> {
    for name in extensions {
        let sql = format!("create extension if not exists {}", quote(name));
        if let Err(cause) = client.batch_execute(&sql).await {
            error!("Failed to create the extension {name}: {cause}");
        }
    }
    Ok(())
}

pub(crate) async fn check_extensions(client: &Client, handlers: &[OperatorHandler]) -> Result<()> {
    if handlers.is_empty() {
        return Ok(());
    }
    let rows = client.query("select extname::text from pg_extension", &[]);
    let rows = rows.await?;
    let installed: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    match missing_extension(handlers, &installed) {
        Some((handler, extension)) => Err(Error::internal(format!(
            "The operator handler \"{handler}\" needs the Postgres extension \"{extension}\", which is not installed in this database. Add it with .extension(\"{extension}\") or install it with CREATE EXTENSION."
        ))),
        None => Ok(()),
    }
}
