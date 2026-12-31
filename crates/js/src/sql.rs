use cargohold_contracts::{
    Cms, Error, Result, TransactionId, Value,
    db::{DbContext, Query},
    json,
};

use crate::{ErrorPart, Js, error_from};

#[derive(Clone, Debug, Default)]
pub struct Sql {
    parts: Vec<Part>,
}

#[derive(Clone, Debug)]
enum Part {
    Text(String),
    Value(Value),
}

pub fn sql(text: impl Js, values: impl IntoIterator<Item = Option<Value>>) -> Sql {
    let text = text.to_text();
    let mut parts = Vec::new();
    let mut rest = text.as_str();
    for (at, value) in values.into_iter().enumerate() {
        let mark = format!("${}", at + 1);
        let Some((before, after)) = rest.split_once(&mark) else {
            break;
        };
        parts.push(Part::Text(before.into()));
        parts.extend(parts_of(value));
        rest = after;
    }
    parts.push(Part::Text(rest.into()));
    Sql { parts }
}

pub fn sql_name(name: impl Js) -> Sql {
    let name = name.to_text().replace('"', "\"\"");
    sql(format!("\"{name}\""), [])
}

pub fn sql_number(number: f64) -> Option<Value> {
    match number.is_finite() {
        true => number.to_json(),
        false => Some(number.to_text().into()),
    }
}

pub fn sql_list(parts: impl IntoIterator<Item = Sql>, between: &Sql) -> Sql {
    let mut parts = parts.into_iter();
    let first = parts.next().unwrap_or_default();
    parts.fold(first, |list, part| list.then(between.clone()).then(part))
}

fn parts_of(value: Option<Value>) -> Vec<Part> {
    match value {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            let mut parts = vec![Part::Text("(".into())];
            for (at, item) in items.into_iter().enumerate() {
                if at > 0 {
                    parts.push(Part::Text(", ".into()));
                }
                parts.extend(parts_of(Some(item)));
            }
            parts.push(Part::Text(")".into()));
            parts
        }
        Some(value) => vec![Part::Value(value)],
    }
}

impl Sql {
    pub fn then(mut self, next: impl Into<Option<Self>>) -> Self {
        self.parts.extend(next.into().unwrap_or_default().parts);
        self
    }

    fn written(self) -> (String, Vec<Value>) {
        let mut text = String::new();
        let mut values = Vec::new();
        for part in self.parts {
            match part {
                Part::Text(own) => text.push_str(&own),
                Part::Value(value) => {
                    values.push(value);
                    text.push_str(&format!("${}", values.len()));
                }
            }
        }
        (text, values)
    }
}

#[derive(Clone)]
pub struct Drizzle {
    cms: Cms,
    transaction: Option<TransactionId>,
}

impl Drizzle {
    pub async fn query(&self, text: impl Js, values: impl Js) -> Result<Value> {
        let values = values.list().cloned().unwrap_or_default();
        let query = Query::new(text.to_text()).params(values);
        let context = DbContext {
            transaction: self.transaction.clone(),
            ..DbContext::default()
        };
        let result = self.cms.db.query(&context, query).await;
        let result = result.map_err(|error| match error.part("cause") {
            Some(cause) => error_from(cause),
            None => error,
        })?;
        Ok(json!({ "rowCount": result.row_count, "rows": result.rows }))
    }

    pub async fn execute(&self, query: Sql) -> Result<Value> {
        let (statement, params) = query.written();
        let context = DbContext {
            transaction: self.transaction.clone(),
            ..DbContext::default()
        };
        let query = Query::new(&*statement).params(params.clone());
        let result = self.cms.db.query(&context, query).await;
        let result = result.map_err(|cause| failed(cause, &statement, params))?;
        Ok(json!({ "rowCount": result.row_count, "rows": result.rows }))
    }
}

pub async fn table_exists(cms: &Cms, name: impl Js) -> Result<bool> {
    let statement = match cms.db.name() {
        "sqlite" => "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = $1",
        _ => {
            "SELECT 1 FROM information_schema.tables WHERE table_name = $1 \
             AND table_schema NOT IN ('information_schema', 'pg_catalog')"
        }
    };
    let query = Query::new(statement).params([name.to_text()]);
    let found = cms.db.query(&DbContext::default(), query).await?;
    Ok(!found.rows.is_empty())
}

fn failed(mut error: Error, statement: &str, params: Vec<Value>) -> Error {
    let params = Value::from(params).to_text();
    error.message = format!("Failed query: {statement}\nparams: {params}");
    error.name = "Error".into();
    error
}

pub trait Connections {
    fn drizzle(&self) -> Drizzle;
    fn drizzle_session(&self, id: Option<&TransactionId>) -> Option<Drizzle>;
}

impl Connections for Cms {
    fn drizzle(&self) -> Drizzle {
        Drizzle {
            cms: self.clone(),
            transaction: None,
        }
    }

    fn drizzle_session(&self, id: Option<&TransactionId>) -> Option<Drizzle> {
        id.filter(|id| id.is_open()).map(|id| Drizzle {
            cms: self.clone(),
            transaction: Some(id.clone()),
        })
    }
}

pub trait Connected {
    fn connected(self) -> Result<Drizzle>;
}

impl Connected for Option<Drizzle> {
    fn connected(self) -> Result<Drizzle> {
        self.ok_or_else(|| Error::internal("The request has no open transaction"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_become_parameters() {
        let ids = sql("id IN $1 AND ", [Some(json!([1, 2]))]);
        let (text, values) = sql("SELECT * FROM a WHERE x = $1 AND ", [Some(json!("y"))])
            .then(ids)
            .then(sql_name("odd\"name"))
            .then(sql(
                " = $1$2 LIMIT $3",
                [Some(json!(true)), None, Some(json!(5))],
            ))
            .written();
        assert_eq!(
            text,
            "SELECT * FROM a WHERE x = $1 AND id IN ($2, $3) AND \"odd\"\"name\" = $4 LIMIT $5"
        );
        assert_eq!(
            values,
            [json!("y"), json!(1), json!(2), json!(true), json!(5)]
        );
    }

    #[test]
    fn lists_are_joined() {
        let parts = ["a", "b"].map(|id| sql("($1)", [Some(json!(id))]));
        let (text, values) = sql_list(parts, &sql(", ", [])).written();
        assert_eq!(text, "($1), ($2)");
        assert_eq!(values, [json!("a"), json!("b")]);
    }
}
