use std::sync::Arc;

use cargohold_contracts::{
    Error, Field, Operator, Result, Value, js_date_string, js_number_to_string, json,
};
use cargohold_fields::{js::to_number, parse_date};
use http::StatusCode;

use crate::{
    handler::{Comparison, Operand as Handled, OperatorHandler, handle, is_handled},
    layout::Stored,
    read::{convert, output},
    schema::{ColumnKind, Dialect},
    sql::{Sql, value_text},
    sqlite,
};

#[derive(Clone, Debug)]
pub(crate) enum Target {
    Column {
        column: Sql,
        field: Option<Arc<Field>>,
        kind: ColumnKind,
        stored: Stored,
        has_many: bool,
        json_path: Vec<String>,
    },
    Related(Vec<(String, Sql, ColumnKind)>),
    RelationTo(Vec<(String, Sql, ColumnKind)>),
}

impl Target {
    pub fn value(&self) -> Sql {
        match self {
            Self::Column { column, .. } => column.clone(),
            Self::Related(targets) | Self::RelationTo(targets) => {
                let mut sql = Sql::from("case");
                for (index, (_, column, _)) in targets.iter().enumerate() {
                    sql.push(" when ").append(column.clone());
                    sql.push(" is not null then ");
                    sql.either("jsonb_build_array(", "json_array(");
                    sql.push(&format!("{index}, "));
                    sql.append(column.clone()).push(")");
                }
                sql.push(" end");
                sql
            }
        }
    }

    pub fn output(&self) -> Sql {
        match self {
            Self::Column { column, kind, .. } => output(kind, column.clone()),
            _ => self.value(),
        }
    }

    pub fn read(&self, value: Value) -> Value {
        match self {
            Self::Column { kind, .. } => convert(kind, value),
            Self::Related(targets) | Self::RelationTo(targets) => {
                let target = value[0].as_u64().map(|index| index as usize);
                match target.and_then(|index| targets.get(index)) {
                    Some((slug, _, kind)) => {
                        json!({ "relationTo": slug, "value": convert(kind, value[1].clone()) })
                    }
                    None => Value::Null,
                }
            }
        }
    }
}

enum Operand {
    Null,
    Text(String),
    Never,
}

fn suffixed(column: &Sql, suffix: &str) -> Sql {
    let mut sql = column.clone();
    sql.push(suffix);
    sql
}

pub(crate) fn joined(separator: &str, mut conditions: Vec<Sql>) -> Option<Sql> {
    if conditions.len() < 2 {
        return conditions.pop();
    }
    let mut sql = Sql::from("(");
    sql.append(Sql::joined(separator, conditions)).push(")");
    Some(sql)
}

pub(crate) fn list(value: &Value) -> Option<Vec<Value>> {
    Some(match value {
        Value::Array(values) => values.clone(),
        Value::String(text) => text.split(',').map(Value::from).collect(),
        Value::Bool(_) | Value::Number(_) => vec![value.clone()],
        _ => return None,
    })
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn date_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => parse_date(text).map(js_date_string),
        Value::Number(number) => number.as_f64().map(|number| js_date_string(number as i64)),
        Value::Array(values) => {
            let mut dates = values.iter().filter_map(date_text);
            dates.next().filter(|_| dates.next().is_none())
        }
        _ => None,
    }
}

fn operand(kind: &ColumnKind, stored: &Stored, value: &Value) -> Operand {
    let is_null = match value {
        Value::Null => true,
        Value::String(text) => match stored {
            Stored::Related(_) => text == "null",
            _ => kind == &ColumnKind::Timestamp && (text.is_empty() || text == "null"),
        },
        _ => false,
    };
    if is_null {
        return Operand::Null;
    }
    let is_related = matches!(stored, Stored::Related(_));
    let text = match kind {
        ColumnKind::Boolean => {
            let text = value_text(value).map(|text| text.to_lowercase());
            text.and_then(|text| match text.as_str() {
                "true" | "1" => Some("1".into()),
                "false" | "0" => Some("0".into()),
                _ => None,
            })
        }
        ColumnKind::Integer | ColumnKind::Serial => {
            let number = to_number(value);
            let is_valid = number.fract() == 0.0
                && number.abs() <= f64::from(i32::MAX)
                && !matches!(value, Value::Bool(_));
            is_valid.then(|| js_number_to_string(number))
        }
        ColumnKind::Numeric => {
            let number = to_number(value);
            (!number.is_nan() && !matches!(value, Value::Bool(_)))
                .then(|| js_number_to_string(number))
        }
        ColumnKind::Timestamp => date_text(value),
        ColumnKind::Uuid => value.as_str().filter(|text| is_uuid(text)).map(Into::into),
        ColumnKind::Enum { options, .. } => {
            value_text(value).filter(|text| options.iter().any(|option| option == text))
        }
        ColumnKind::Json => Some(value.to_string()),
        ColumnKind::Geometry => Some(sqlite::point_text(value)),
        ColumnKind::Custom(_) | ColumnKind::Locale | ColumnKind::Text | ColumnKind::Varchar => {
            value_text(value).filter(|_| !is_related || !value.is_object())
        }
    };
    text.map_or(Operand::Never, Operand::Text)
}

fn single(kind: &ColumnKind, stored: &Stored, value: &Value) -> Operand {
    let is_number = matches!(
        kind,
        ColumnKind::Integer | ColumnKind::Numeric | ColumnKind::Serial
    );
    let is_word = is_number
        && !matches!(stored, Stored::Related(_))
        && value.is_string()
        && to_number(value).is_nan();
    if is_word {
        return Operand::Null;
    }
    operand(kind, stored, value)
}

pub(crate) fn is_comparable(target: &Target, operator: Operator, value: &Value) -> bool {
    if operator == Operator::In {
        return list(value).is_some();
    }
    match target {
        Target::Column {
            kind,
            stored,
            json_path,
            ..
        } => !json_path.is_empty() || !matches!(single(kind, stored, value), Operand::Null),
        Target::Related(_) | Target::RelationTo(_) => !is_nothing(value),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Rules<'a> {
    pub handlers: &'a [OperatorHandler],
    pub locale: Option<&'a str>,
    pub path: &'a str,
    pub dialect: Dialect,
}

impl Rules<'_> {
    fn refused(&self, operator: Operator) -> Error {
        Error::query([format!("{}.{operator}", self.path)])
    }
}

fn is_spatial(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::Intersects | Operator::Near | Operator::Within
    )
}

fn is_geometry(value: &Value) -> bool {
    let kind = value["type"].as_str().map(str::to_ascii_lowercase);
    let depth = match kind.as_deref() {
        Some("point") => 0,
        Some("linestring" | "multipoint") => 1,
        Some("polygon" | "multilinestring") => 2,
        Some("multipolygon") => 3,
        Some("geometrycollection") => {
            let geometries = value["geometries"].as_array();
            return geometries.is_some_and(|items| items.iter().all(is_geometry));
        }
        _ => return false,
    };
    has_positions(&value["coordinates"], depth)
}

fn has_positions(value: &Value, depth: usize) -> bool {
    value.as_array().is_some_and(|items| match depth {
        0 => items.len() != 1,
        _ => items.iter().all(|item| has_positions(item, depth - 1)),
    })
}

pub(crate) fn compare(
    target: &Target,
    operator: Operator,
    value: &Value,
    rules: Rules<'_>,
) -> Result<Option<Sql>> {
    match target {
        Target::Column {
            column,
            field,
            kind,
            stored,
            has_many,
            json_path,
        } => {
            if !json_path.is_empty() {
                if is_spatial(operator) {
                    return Err(rules.refused(operator));
                }
                return json_condition(column, json_path, operator, value, rules.dialect);
            }
            let kind = match kind {
                ColumnKind::Enum { .. } | ColumnKind::Uuid if rules.dialect == Dialect::Sqlite => {
                    &ColumnKind::Text
                }
                kind => kind,
            };
            let column = Column {
                column,
                field: field.as_deref(),
                kind,
                original_operator: operator,
                stored,
                has_many: *has_many,
                rules,
            };
            column.condition(operator, value)
        }
        Target::Related(columns) => Ok(related(columns, operator, value)),
        Target::RelationTo(columns) => {
            let condition = |slugs: &[&Value]| {
                let conditions = slugs.iter().map(|slug| {
                    let column = columns
                        .iter()
                        .find(|(name, ..)| slug.as_str() == Some(name))
                        .ok_or_else(|| Error::query([rules.path]))?;
                    Ok(suffixed(&column.1, " is not null"))
                });
                let conditions = conditions.collect::<Result<Vec<_>>>()?;
                Ok(Some(
                    joined(" or ", conditions).unwrap_or_else(|| "false".into()),
                ))
            };
            match (operator, value) {
                (Operator::Exists, value) => {
                    let exists = is_true(value);
                    let suffix = if exists { " is not null" } else { " is null" };
                    let separator = if exists { " or " } else { " and " };
                    let columns = columns
                        .iter()
                        .map(|(_, column, _)| suffixed(column, suffix));
                    Ok(joined(separator, columns.collect()))
                }
                (_, Value::Array(values)) => condition(&values.iter().collect::<Vec<_>>()),
                _ => condition(&[value]),
            }
        }
    }
}

pub(crate) fn is_nothing(value: &Value) -> bool {
    value.is_null() || value.as_str() == Some("null")
}

pub(crate) fn is_true(value: &Value) -> bool {
    value.as_bool() == Some(true) || value.as_str() == Some("true")
}

fn related(
    columns: &[(String, Sql, ColumnKind)],
    operator: Operator,
    value: &Value,
) -> Option<Sql> {
    let negated = |condition: Option<Sql>| {
        let mut sql = Sql::from("not coalesce(");
        sql.append(condition?).push(", false)");
        Some(sql)
    };
    let nothing = |suffix: &str, separator: &str| {
        let columns = columns
            .iter()
            .map(|(_, column, _)| suffixed(column, suffix));
        joined(separator, columns.collect())
    };
    let is_null = is_nothing(value);
    match operator {
        Operator::Exists if is_true(value) => nothing(" is not null", " or "),
        Operator::Exists => nothing(" is null", " and "),
        Operator::NotEquals if is_null => nothing(" is not null", " or "),
        Operator::NotEquals | Operator::NotLike => {
            negated(related(columns, Operator::Equals, value))
        }
        Operator::NotIn => negated(related(columns, Operator::In, value)),
        Operator::Equals | Operator::Like if is_null => nothing(" is null", " and "),
        Operator::In | Operator::All | Operator::Equals | Operator::Contains | Operator::Like => {
            let values = match value {
                Value::Array(values) => values.clone(),
                value if operator == Operator::In => list(value)?,
                value => vec![value.clone()],
            };
            let mut conditions = Vec::new();
            for (slug, column, kind) in columns {
                let stored = Stored::Related(slug.clone());
                let ids = values.iter().filter_map(|value| {
                    let value = match value {
                        Value::Object(value) if value.contains_key("relationTo") => {
                            let is_same = value["relationTo"].as_str() == Some(slug);
                            value.get("value").filter(|_| is_same)?
                        }
                        value => value,
                    };
                    match operand(kind, &stored, value) {
                        Operand::Text(id) => Some(Some(id)),
                        _ => None,
                    }
                });
                let ids: Vec<_> = ids.collect();
                if !ids.is_empty() {
                    let mut own = column.clone();
                    own.is_any(ids);
                    conditions.push(own);
                }
            }
            if operator == Operator::In && values.iter().any(Value::is_null) {
                conditions.extend(nothing(" is null", " and "));
            }
            Some(joined(" or ", conditions).unwrap_or_else(|| "false".into()))
        }
        _ => None,
    }
}

struct Column<'a> {
    column: &'a Sql,
    field: Option<&'a Field>,
    kind: &'a ColumnKind,
    original_operator: Operator,
    stored: &'a Stored,
    has_many: bool,
    rules: Rules<'a>,
}

impl Column<'_> {
    fn is_handled(&self, operator: Operator) -> bool {
        let field = self.field.filter(|_| !self.rules.handlers.is_empty());
        field.is_some_and(|field| is_handled(self.rules.handlers, operator, field))
    }

    fn text(&self) -> Sql {
        if matches!(self.kind, ColumnKind::Varchar | ColumnKind::Text) {
            self.column.clone()
        } else {
            let mut text = self.column.clone();
            text.either("::text", "");
            text
        }
    }

    fn matching(&self, operator: Operator, value: &Value) -> Sql {
        let text = value_text(value).unwrap_or_else(|| "null".into());
        self.compared(operator, format!("%{text}%").into())
    }

    fn compared(&self, operator: Operator, value: Value) -> Sql {
        let mut column = match operator {
            Operator::Contains | Operator::Like | Operator::NotLike => self.text(),
            _ => self.column.clone(),
        };
        let mut value = Handled::Value(value);
        if let Some(field) = self.field {
            let mut comparison = Comparison {
                column,
                value,
                field,
                kind: self.kind,
                locale: self.rules.locale,
                operator,
                original_operator: self.original_operator,
                path: self.rules.path,
            };
            if let Some(replaced) = handle(self.rules.handlers, &mut comparison) {
                return replaced;
            }
            (column, value) = (comparison.column, comparison.value);
        }
        match operator {
            Operator::NotEquals => column.push(" <> "),
            Operator::In => column.either(" = any(", " in ("),
            Operator::NotIn => column.either(" <> all(", " not in ("),
            Operator::Contains | Operator::Like => column.either(" ilike ", " like "),
            Operator::NotLike => column.either(" not ilike ", " not like "),
            operator => column.push(comparison(operator).unwrap_or(" = ")),
        };
        column.append(value.sql());
        if let Operator::In | Operator::NotIn = operator {
            column.push(")");
        }
        column
    }

    fn condition(&self, operator: Operator, value: &Value) -> Result<Option<Sql>> {
        let Self { column, stored, .. } = self;
        let is_related = matches!(stored, Stored::Related(_));
        let is_exact = is_related
            || matches!(
                self.kind,
                ColumnKind::Numeric | ColumnKind::Integer | ColumnKind::Serial | ColumnKind::Uuid
            );
        let is_sqlite = self.rules.dialect == Dialect::Sqlite;
        let is_converted = is_sqlite && (is_exact || self.kind == &ColumnKind::Timestamp);
        let is_text = matches!(self.kind, ColumnKind::Text | ColumnKind::Varchar);
        let is_null = || suffixed(column, " is null");
        let is_not_null = || suffixed(column, " is not null");
        let operand = |value: &Value| operand(self.kind, stored, value);
        if let Stored::DateOnly(timezone) = stored
            && let Some(condition) = on_day(column, timezone, operator, value, self.rules.dialect)
        {
            return Ok(Some(condition));
        }
        if self.kind == &ColumnKind::Geometry && !is_sqlite {
            match operator {
                Operator::Exists | Operator::Within | Operator::Intersects => {}
                Operator::Like => return Ok(Some("false".into())),
                _ if value.is_null() => {}
                _ => return Ok(None),
            }
        } else if is_spatial(operator) {
            return Err(self.rules.refused(operator));
        }
        if let Operator::Within | Operator::Intersects = operator
            && !is_geometry(value)
        {
            return Err(self.rules.refused(operator));
        }
        Ok(Some(match operator {
            Operator::Exists if is_true(value) => is_not_null(),
            Operator::Exists => is_null(),
            Operator::Equals if is_related && value.is_array() => {
                return self.condition(Operator::In, value);
            }
            Operator::NotEquals if is_related && value.is_array() => {
                return self.condition(Operator::NotIn, value);
            }
            Operator::Equals => match single(self.kind, stored, value) {
                Operand::Null => is_null(),
                Operand::Text(text) => self.compared(operator, text.into()),
                Operand::Never => "false".into(),
            },
            Operator::NotEquals => match single(self.kind, stored, value) {
                Operand::Null => is_not_null(),
                Operand::Never if self.kind == &ColumnKind::Timestamp => is_null(),
                Operand::Text(text) => {
                    let mut condition = Sql::from("(");
                    condition.append(is_null()).push(" or ");
                    condition
                        .append(self.compared(operator, text.into()))
                        .push(")");
                    condition
                }
                Operand::Never => "true".into(),
            },
            Operator::In | Operator::NotIn | Operator::All => {
                let Some(values) = list(value) else {
                    return Ok(None);
                };
                let is_number = matches!(
                    self.kind,
                    ColumnKind::Integer | ColumnKind::Numeric | ColumnKind::Serial
                );
                let skips_empty = operator == Operator::NotIn && is_number && !is_related;
                let mut has_null = false;
                let mut items = Vec::with_capacity(values.len());
                for value in &values {
                    let is_blank =
                        is_number && value.as_str().is_some_and(|text| text.trim().is_empty());
                    match operand(value) {
                        Operand::Null => has_null = true,
                        Operand::Text(text) if !is_blank => items.push(Value::from(text)),
                        _ => has_null |= skips_empty,
                    }
                }
                let mut conditions = Vec::new();
                if operator == Operator::NotIn {
                    if items.is_empty() {
                        return Ok(Some(if has_null {
                            is_not_null()
                        } else {
                            "true".into()
                        }));
                    }
                    conditions.push(self.compared(operator, items.into()));
                    if is_related && !has_null {
                        conditions.push(is_null());
                    }
                } else {
                    if !items.is_empty() || self.is_handled(Operator::In) {
                        conditions.push(self.compared(Operator::In, items.into()));
                    }
                    if has_null {
                        conditions.push(is_null());
                    }
                }
                joined(" or ", conditions).unwrap_or_else(|| "false".into())
            }
            Operator::GreaterThan
            | Operator::GreaterThanEqual
            | Operator::LessThan
            | Operator::LessThanEqual => match operand(value) {
                Operand::Text(_) if self.kind == &ColumnKind::Geometry => {
                    self.compared(operator, value.to_string().into())
                }
                Operand::Text(text) if is_sqlite && self.kind == &ColumnKind::Numeric => {
                    self.compared(operator, text.replace("Infinity", "9e999").into())
                }
                Operand::Text(text) => self.compared(operator, text.into()),
                Operand::Null | Operand::Never => "false".into(),
            },
            Operator::NotLike if is_converted && !is_exact => match operand(value) {
                Operand::Text(text) => self.compared(operator, text.into()),
                Operand::Null | Operand::Never => "false".into(),
            },
            Operator::Like if is_exact => return self.condition(Operator::Equals, value),
            Operator::NotLike if is_exact && !is_text => {
                return self.condition(Operator::NotEquals, value);
            }
            Operator::Like => {
                let text = value_text(value).unwrap_or_else(|| "null".into());
                let words = text.split(' ');
                let words = words.map(|word| self.matching(operator, &word.into()));
                joined(" and ", words.collect()).unwrap_or_else(|| "true".into())
            }
            Operator::NotLike => {
                let text = value_text(value).unwrap_or_else(|| "null".into());
                self.compared(operator, text.into())
            }
            Operator::Contains if is_related && is_nothing(value) => "false".into(),
            Operator::Contains if is_related || self.has_many && **stored == Stored::Choice => {
                let operator = if value.is_array() {
                    Operator::In
                } else {
                    Operator::Equals
                };
                return self.condition(operator, value);
            }
            Operator::Contains => match value {
                Value::Array(values) if self.has_many => {
                    let conditions = values.iter().map(|value| self.matching(operator, value));
                    joined(" or ", conditions.collect()).unwrap_or_else(|| "false".into())
                }
                value if is_converted => match operand(value) {
                    Operand::Text(text) => self.matching(operator, &text.into()),
                    Operand::Null | Operand::Never => "false".into(),
                },
                value => self.matching(operator, value),
            },
            Operator::Within | Operator::Intersects => {
                let mut condition = Sql::from(if operator == Operator::Within {
                    "ST_Within("
                } else {
                    "ST_Intersects("
                });
                condition.append((*column).clone());
                condition.push(", ST_GeomFromGeoJSON(");
                condition.bind(Some(value.to_string())).push("))");
                condition
            }
            Operator::Near => return Ok(None),
        }))
    }
}

fn comparison(operator: Operator) -> Option<&'static str> {
    Some(match operator {
        Operator::GreaterThan => " > ",
        Operator::GreaterThanEqual => " >= ",
        Operator::LessThan => " < ",
        Operator::LessThanEqual => " <= ",
        _ => return None,
    })
}

fn on_day(
    column: &Sql,
    timezone: &str,
    operator: Operator,
    value: &Value,
    dialect: Dialect,
) -> Option<Sql> {
    let day = value.as_str().filter(|day| day.len() == 10)?;
    if !js_date_string(parse_date(day)?).starts_with(day) {
        return None;
    }
    let is_offset = timezone.starts_with(['+', '-']);
    let starts = match dialect {
        Dialect::Postgres => None,
        Dialect::Sqlite => {
            let start = |days| sqlite::day_start(day, days, timezone);
            Some([start(0)?, start(1)?])
        }
    };
    let bound = |symbol: &str, days: &str| {
        let mut sql = column.clone();
        sql.push(symbol);
        if let Some([start, end]) = &starts {
            let bound = if days.is_empty() { start } else { end };
            sql.bind(Some(bound.clone()));
            return sql;
        }
        sql.push("(").bind(Some(day.into()));
        sql.push("::date").push(days);
        sql.push(")::timestamp at time zone ")
            .bind(Some(timezone.into()));
        sql.push(if is_offset { "::interval" } else { "::text" });
        sql
    };
    let within = || {
        let mut sql = Sql::from("(");
        sql.append(bound(" >= ", "")).push(" and ");
        sql.append(bound(" < ", " + 1")).push(")");
        sql
    };
    Some(match operator {
        Operator::Equals => within(),
        Operator::NotEquals => {
            let mut sql = Sql::from("not coalesce(");
            sql.append(within()).push(", false)");
            sql
        }
        Operator::GreaterThan => bound(" >= ", " + 1"),
        Operator::GreaterThanEqual => bound(" >= ", ""),
        Operator::LessThan => bound(" < ", ""),
        Operator::LessThanEqual => bound(" < ", " + 1"),
        _ => return None,
    })
}

fn json_path(segments: &[String]) -> Result<String> {
    let mut path = String::from("$");
    for segment in segments {
        let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        if segment.is_empty() || !segment.bytes().all(is_word) {
            return Err(Error::api(
                "Invalid path segment. Only alphanumeric characters and underscores are permitted.",
                StatusCode::BAD_REQUEST,
            ));
        }
        if segment.bytes().all(|byte| byte.is_ascii_digit()) {
            let length = path.strip_suffix("[*]").map_or(path.len(), str::len);
            path.truncate(length);
            path.push_str(&format!("[{segment}][*]"));
        } else {
            path.push_str(&format!(".\"{segment}\"[*]"));
        }
    }
    Ok(path)
}

fn text_with_nul(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) => Some(text.as_str()).filter(|text| text.contains('\0')),
        Value::Array(values) => values.iter().find_map(text_with_nul),
        Value::Object(values) => values.values().find_map(text_with_nul),
        _ => None,
    }
}

fn json_condition(
    column: &Sql,
    segments: &[String],
    operator: Operator,
    value: &Value,
    dialect: Dialect,
) -> Result<Option<Sql>> {
    let path = json_path(segments)?;
    if dialect == Dialect::Sqlite {
        return Ok(sqlite::json_condition(
            column,
            segments,
            operator,
            value,
            list(value),
        ));
    }
    if let Some(text) = text_with_nul(value) {
        return Err(Error::api(
            format!("{text} is not allowed as a JSON query value"),
            StatusCode::BAD_REQUEST,
        ));
    }
    let exists = |filter: &str, value: Option<&Value>| {
        let mut sql = Sql::from("jsonb_path_exists(");
        sql.append(column.clone());
        sql.push(", ").bind(Some(format!("{path}{filter}")));
        sql.push("::jsonpath");
        if let Some(value) = value {
            let value = json!({ "value": value }).to_string();
            sql.push(", ").bind(Some(value)).push("::jsonb");
        }
        sql.push(")");
        sql
    };
    let like = || {
        let text = value_text(value).unwrap_or_else(|| "null".into());
        let text = Value::from(text);
        exists(&format!(" ? (@ like_regex {text} flag \"iq\")"), None)
    };
    let not = |condition: Sql| {
        let mut sql = Sql::from("not ");
        sql.append(condition);
        sql
    };
    let each = |filter: &str, separator: &str, empty: &str| {
        let conditions = list(value)?
            .iter()
            .map(|value| exists(filter, Some(value)))
            .collect();
        Some(joined(separator, conditions).unwrap_or_else(|| empty.into()))
    };
    Ok(match operator {
        Operator::Exists if is_true(value) => Some(exists("", None)),
        Operator::Exists => Some(not(exists("", None))),
        Operator::Equals => Some(exists(" ? (@ == $value)", Some(value))),
        Operator::NotEquals => Some(exists(" ? (@ != $value)", Some(value))),
        Operator::In | Operator::All => each(" ? (@ == $value)", " or ", "false"),
        Operator::NotIn => each(" ? (@ != $value)", " and ", "true"),
        Operator::Like | Operator::Contains => Some(like()),
        Operator::NotLike => Some(not(like())),
        operator => {
            comparison(operator).map(|symbol| exists(&format!(" ? (@{symbol}$value)"), Some(value)))
        }
    })
}

pub(crate) fn near(column: &Sql, value: &Value) -> Option<(Sql, Sql)> {
    let values: Vec<f64> = match value {
        Value::Array(values) => values
            .iter()
            .map(|value| value.as_f64().unwrap_or(f64::NAN))
            .collect(),
        Value::String(text) => text
            .split(',')
            .map(|part| to_number(&part.into()))
            .collect(),
        _ => return None,
    };
    let number = |index: usize| values.get(index).copied().filter(|value| !value.is_nan());
    let (Some(longitude), Some(latitude)) = (number(0), number(1)) else {
        let has_distance = number(2).or(number(3)).is_some();
        return has_distance.then(|| ("false".into(), column.clone()));
    };
    let point = || {
        let mut sql = Sql::from("ST_SetSRID(ST_MakePoint(");
        sql.bind(Some(js_number_to_string(longitude))).push(", ");
        sql.bind(Some(js_number_to_string(latitude)))
            .push("), 4326)");
        sql
    };
    let mut conditions = Vec::new();
    if let Some(distance) = number(2) {
        let mut sql = Sql::from("ST_DWithin(");
        sql.append(column.clone()).push("::geography, ");
        sql.append(point()).push("::geography, ");
        sql.bind(Some(js_number_to_string(distance))).push(")");
        conditions.push(sql);
    }
    if let Some(distance) = number(3) {
        let mut sql = Sql::from("ST_Distance(");
        sql.append(column.clone()).push("::geography, ");
        sql.append(point()).push("::geography) >= ");
        sql.bind(Some(js_number_to_string(distance)));
        conditions.push(sql);
    }
    let mut distance = column.clone();
    distance.push(" <-> ").append(point());
    Some((joined(" and ", conditions)?, distance))
}
