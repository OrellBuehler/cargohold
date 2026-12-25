use cargohold_contracts::{
    Clause, Condition, Document, Error, Operator, Result, Sort, SortKey, Value, Where,
};
use cargohold_sql::{Column, ColumnType, Table, Values};
use tokio_postgres::{
    Row,
    types::{ToSql, Type},
};

use crate::schema::{quote, type_name};

pub(crate) struct Query<'a> {
    table: &'a Table,
    parameters: Vec<Option<String>>,
}

impl<'a> Query<'a> {
    pub fn new(table: &'a Table) -> Self {
        Self {
            table,
            parameters: Vec::new(),
        }
    }

    pub fn parameters(&self) -> Vec<(&(dyn ToSql + Sync), Type)> {
        self.parameters
            .iter()
            .map(|parameter| (parameter as _, Type::TEXT))
            .collect()
    }

    pub fn columns(&self) -> String {
        let mut columns: Vec<_> = self
            .table
            .columns
            .iter()
            .map(|column| {
                let name = quote(&column.name);
                match column.column_type {
                    ColumnType::Timestamp => format!(
                        "to_char({name} at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')"
                    ),
                    ColumnType::Point => format!("st_asgeojson({name})"),
                    _ => format!("{name}::text"),
                }
            })
            .collect();
        if let Some(relations) = &self.table.relations {
            let targets: Vec<_> = relations
                .targets
                .values()
                .map(|index| quote(&relations.table.columns[*index].name))
                .collect();
            columns.push(format!(
                "(select json_agg(json_build_array(\"path\", {}) order by \"order\", {name}.\"id\")::text \
                from {name} where \"parent_id\" = {}.\"id\")",
                targets.join(", "),
                quote(&self.table.name),
                name = quote(&relations.table.name),
            ));
        }
        columns.join(", ")
    }

    pub fn select(&self) -> String {
        format!("select {} from {}", self.columns(), quote(&self.table.name))
    }

    pub fn insert(&mut self, values: Values<'_>) -> String {
        let table = quote(&self.table.name);
        let (columns, bound): (Vec<_>, Vec<_>) = values
            .columns
            .into_iter()
            .map(|(column, value)| (quote(&column.name), self.bind(column.column_type, value)))
            .unzip();
        let insert = if columns.is_empty() {
            format!("insert into {table} default values returning \"id\"")
        } else {
            format!(
                "insert into {table} ({}) values ({}) returning \"id\"",
                columns.join(", "),
                bound.join(", ")
            )
        };
        let mut related = String::new();
        if let Some(relations) = &self.table.relations
            && !values.relations.is_empty()
        {
            let targets: Vec<_> = relations
                .targets
                .values()
                .map(|index| &relations.table.columns[*index])
                .collect();
            let mut rows = Vec::with_capacity(values.relations.len());
            for row in values.relations {
                let mut cells = vec![
                    self.bind(
                        ColumnType::Integer,
                        row.order.map(|order| order.to_string()),
                    ),
                    self.bind(ColumnType::Varchar, Some(row.path.into())),
                ];
                for target in &targets {
                    cells.push(if target.name == row.target.name {
                        self.bind(target.column_type, row.id.clone())
                    } else {
                        format!("null::{}", type_name(target.column_type))
                    });
                }
                rows.push(format!("({})", cells.join(", ")));
            }
            let names: Vec<_> = targets.iter().map(|target| quote(&target.name)).collect();
            related = format!(
                ", related as (insert into {} (\"parent_id\", \"order\", \"path\", {}) \
                select doc.\"id\", item.* from doc, (values {}) as item)",
                quote(&relations.table.name),
                names.join(", "),
                rows.join(", "),
            );
        }
        format!("with doc as ({insert}){related} select \"id\"::text from doc")
    }

    pub fn by_id(&mut self, id: Option<String>) -> String {
        let column = self.table.id();
        let id = self.bind(column.column_type, id);
        format!("{} where \"id\" = {id}", self.select())
    }

    fn bind(&mut self, column_type: ColumnType, value: Option<String>) -> String {
        self.parameters.push(value);
        let position = self.parameters.len();
        match column_type {
            ColumnType::Point => format!("st_geomfromgeojson(${position}::text)"),
            _ => format!("${position}::{}", type_name(column_type)),
        }
    }

    fn column(&self, path: &str) -> Result<&'a Column> {
        let path = path.replace("__", ".");
        match self.table.column(&path) {
            Some(column) => Ok(column),
            None if self.table.has_field(&path) => {
                Err(Error::not_implemented(&format!("querying {path}")))
            }
            None => Err(Error::query([path])),
        }
    }

    pub fn filter(&mut self, filter: &Where) -> Result<String> {
        Ok(self
            .all(filter)?
            .map(|condition| format!(" where {condition}"))
            .unwrap_or_default())
    }

    fn all(&mut self, filter: &Where) -> Result<Option<String>> {
        let mut conditions = Vec::new();
        for clause in &filter.0 {
            match clause {
                Clause::And(filters) => conditions.extend(self.group(filters, " and ")?),
                Clause::Or(filters) => conditions.extend(self.group(filters, " or ")?),
                Clause::Field(condition) => conditions.extend(self.condition(condition)?),
                Clause::Invalid(path) => return Err(Error::query([path])),
            }
        }
        Ok(join(conditions, " and "))
    }

    fn group(&mut self, filters: &[Where], separator: &str) -> Result<Option<String>> {
        let mut conditions = Vec::new();
        for filter in filters {
            conditions.extend(self.all(filter)?);
        }
        Ok(join(conditions, separator))
    }

    fn condition(&mut self, condition: &Condition) -> Result<Option<String>> {
        let column = self.column(&condition.path)?;
        let mut conditions = Vec::new();
        for (operator, value) in &condition.operators {
            conditions.push(self.compare(column, *operator, value)?);
        }
        Ok(join(conditions, " and "))
    }

    fn compare(&mut self, column: &Column, operator: Operator, value: &Value) -> Result<String> {
        let name = quote(&column.name);
        let sign = match operator {
            Operator::Exists => {
                let is_wanted = !matches!(value, Value::Bool(false) | Value::Null)
                    && value.as_str() != Some("false");
                let not = if is_wanted { "not " } else { "" };
                return Ok(format!("{name} is {not}null"));
            }
            Operator::Equals if value.is_null() => return Ok(format!("{name} is null")),
            Operator::NotEquals if value.is_null() => return Ok(format!("{name} is not null")),
            Operator::In | Operator::NotIn => return self.compare_list(column, operator, value),
            Operator::Equals => "=",
            Operator::NotEquals => "<>",
            Operator::GreaterThan => ">",
            Operator::GreaterThanEqual => ">=",
            Operator::LessThan => "<",
            Operator::LessThanEqual => "<=",
            Operator::All
            | Operator::Contains
            | Operator::Intersects
            | Operator::Like
            | Operator::Near
            | Operator::NotLike
            | Operator::Within => {
                return Err(Error::not_implemented(&format!("the operator {operator}")));
            }
        };
        let value = column.column_type.to_text(value)?;
        let value = self.bind(column.column_type, value);
        Ok(if operator == Operator::NotEquals {
            format!("({name} is null or {name} <> {value})")
        } else {
            format!("{name} {sign} {value}")
        })
    }

    fn compare_list(
        &mut self,
        column: &Column,
        operator: Operator,
        value: &Value,
    ) -> Result<String> {
        let items = match value {
            Value::Array(items) => items.clone(),
            Value::String(items) => items.split(',').map(Value::from).collect(),
            value => vec![value.clone()],
        };
        let is_in = operator == Operator::In;
        if items.is_empty() {
            return Ok(if is_in { "false" } else { "true" }.into());
        }
        let mut values = Vec::with_capacity(items.len());
        for item in &items {
            let item = column.column_type.to_text(item)?;
            values.push(self.bind(column.column_type, item));
        }
        let not = if is_in { "" } else { "not " };
        Ok(format!(
            "{} {not}in ({})",
            quote(&column.name),
            values.join(", ")
        ))
    }

    pub fn order(&self, sort: Option<&Sort>) -> String {
        let fallback = SortKey {
            path: if self.table.column("createdAt").is_some() {
                "createdAt"
            } else {
                "id"
            },
            descending: true,
        };
        let mut keys: Vec<_> = sort.into_iter().flat_map(Sort::keys).collect();
        if keys.iter().all(|key| key.path != fallback.path) {
            keys.push(fallback);
        }
        let keys: Vec<_> = keys
            .iter()
            .filter_map(|key| {
                let column = self.column(key.path).ok()?;
                let direction = if key.descending { "desc" } else { "asc" };
                Some(format!("{} {direction}", quote(&column.name)))
            })
            .collect();
        format!(" order by {}", keys.join(", "))
    }
}

fn join(conditions: Vec<String>, separator: &str) -> Option<String> {
    match conditions.len() {
        0 => None,
        1 => conditions.into_iter().next(),
        _ => Some(format!("({})", conditions.join(separator))),
    }
}

pub(crate) fn document(table: &Table, row: &Row) -> Result<Document> {
    let values: Vec<Option<&str>> = (0..row.len())
        .map(|index| row.try_get(index))
        .collect::<Result<_, _>>()?;
    let (values, relations) = values.split_at(table.columns.len());
    table.document(values, relations.first().copied().flatten())
}
