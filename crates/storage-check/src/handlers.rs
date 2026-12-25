use cargohold_contracts::{Error, Operator, Result, Value, json};
use cargohold_db_postgres::{Comparison, Operand, OperatorHandler, Sql, postgres_unaccent};

fn lower(operand: Sql) -> Sql {
    let mut sql = Sql::from("lower(");
    sql.append(operand).push(")");
    sql
}

fn case_insensitive(comparison: &Comparison<'_>) -> (Sql, Operand) {
    let (column, value) = (comparison.column.clone(), comparison.value.clone());
    let setting = comparison.field.custom.get("useCaseInsensitiveComparison");
    if setting == Some(&Value::Bool(true)) {
        (lower(column), Operand::Sql(lower(value.sql())))
    } else {
        (column, value)
    }
}

fn available_without_values(comparison: &Comparison<'_>) -> (Sql, Operand) {
    let is_empty = matches!(&comparison.value, Operand::Value(value) if *value == json!([]));
    let value = if is_empty && comparison.field.name.as_deref() == Some("availability") {
        Operand::Value(json!(["available"]))
    } else {
        comparison.value.clone()
    };
    (comparison.column.clone(), value)
}

fn same_ids(comparison: &Comparison<'_>) -> (Sql, Operand) {
    if comparison.field.name.as_deref() == Some("id") {
        (
            Sql::from("'same-value'"),
            Operand::Value("same-value".into()),
        )
    } else {
        (comparison.column.clone(), comparison.value.clone())
    }
}

pub fn handler(name: &str) -> Result<OperatorHandler> {
    Ok(match name {
        "always-false-not-equals" => {
            OperatorHandler::replace(name, [Operator::NotEquals], |_| Sql::from("false"))
        }
        "capture-value" => OperatorHandler::replace(name, [Operator::Contains], |comparison| {
            let mut sql = comparison.column.clone();
            sql.push(" ilike ").append(comparison.value.clone().sql());
            sql
        }),
        "case-insensitive-custom-field" => {
            OperatorHandler::transform(name, [Operator::NotEquals], case_insensitive)
                .field_types(["text"])
        }
        "custom-lower" => OperatorHandler::transform(name, [Operator::Contains], |comparison| {
            let value = match &comparison.value {
                Operand::Value(Value::String(text)) => Operand::Value(text.to_lowercase().into()),
                value => value.clone(),
            };
            (lower(comparison.column.clone()), value)
        }),
        "empty-in-availability" => {
            OperatorHandler::transform(name, [Operator::In], available_without_values)
                .field_types(["text"])
        }
        "postgres-unaccent" => postgres_unaccent(),
        "system-id-constraint" => OperatorHandler::transform(name, [Operator::NotEquals], same_ids),
        _ => return Err(Error::internal(format!("Unknown operator handler {name}"))),
    })
}
