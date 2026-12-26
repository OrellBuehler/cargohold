use std::sync::OnceLock;

use cargohold_contracts::{Value, js_date_string, js_number_to_string};
use cargohold_fields::parse_date;

use crate::{
    schema::{Column, ColumnKind, Dialect},
    write::is_truthy,
};

const MAX_CONDITIONS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sql {
    text: String,
    marks: Vec<(usize, Mark)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Mark {
    Bind(Option<String>),
    Either(Box<[Sql; 2]>),
    List(Vec<Option<String>>, OnceLock<String>),
    Schema,
}

impl From<&str> for Sql {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            marks: Vec::new(),
        }
    }
}

impl Sql {
    pub fn value(value: &Value) -> Self {
        let mut sql = Self::default();
        match value {
            Value::Array(values) => sql.list(values.iter().map(value_text)),
            value => sql.bind(value_text(value)),
        };
        sql
    }

    pub fn numbered(text: String, binds: Vec<Option<String>>) -> Self {
        let mut sql = Self::default();
        let mut rest = text.as_str();
        while let Some(at) = rest.find('$') {
            let digits = rest[at + 1..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let number = rest[at + 1..at + 1 + digits].parse::<usize>().ok();
            match number.and_then(|number| binds.get(number.checked_sub(1)?)) {
                Some(value) => sql.push(&rest[..at]).bind(value.clone()),
                None => sql.push(&rest[..at + 1 + digits]),
            };
            rest = &rest[at + 1 + digits..];
        }
        sql.push(rest);
        sql
    }

    pub fn push(&mut self, text: &str) -> &mut Self {
        self.text.push_str(text);
        self
    }

    pub fn name(&mut self, name: &str) -> &mut Self {
        push_name(&mut self.text, name);
        self
    }

    pub fn table(&mut self, name: &str) -> &mut Self {
        self.marks.push((self.text.len(), Mark::Schema));
        self.name(name)
    }

    pub fn cast(&mut self, kind: &ColumnKind) -> &mut Self {
        let mut cast = Self::from("::");
        if matches!(kind, ColumnKind::Enum { .. } | ColumnKind::Locale) {
            cast.marks.push((cast.text.len(), Mark::Schema));
        }
        cast.push(&kind.type_name());
        self.either(cast, "")
    }

    pub fn column(&mut self, table: &str, column: &str) -> &mut Self {
        self.name(table).push(".").name(column)
    }

    pub fn bind(&mut self, value: Option<String>) -> &mut Self {
        self.marks.push((self.text.len(), Mark::Bind(value)));
        self
    }

    fn bind_either(&mut self, postgres: Option<String>, sqlite: Option<String>) -> &mut Self {
        let mut either = [Self::default(), Self::default()];
        either[0].bind(postgres);
        either[1].bind(sqlite);
        let [postgres, sqlite] = either;
        self.either(postgres, sqlite)
    }

    pub fn list(&mut self, values: impl IntoIterator<Item = Option<String>>) -> &mut Self {
        let list = Mark::List(values.into_iter().collect(), OnceLock::new());
        self.marks.push((self.text.len(), list));
        self
    }

    pub fn is_any(&mut self, values: impl IntoIterator<Item = Option<String>>) -> &mut Self {
        self.either(" = any(", " in (").list(values).push(")")
    }

    pub fn either(&mut self, postgres: impl Into<Self>, sqlite: impl Into<Self>) -> &mut Self {
        let either = Mark::Either(Box::new([postgres.into(), sqlite.into()]));
        self.marks.push((self.text.len(), either));
        self
    }

    pub(crate) fn array(&mut self) -> &mut Self {
        self.either("json_build_array(", "json_array(")
    }

    pub(crate) fn rows(&mut self) -> &mut Self {
        self.either("(select json_agg(", "json((select json_group_array(")
    }

    pub(crate) fn end_rows(&mut self) -> &mut Self {
        self.either(")", "))")
    }

    pub fn append(&mut self, other: Self) -> &mut Self {
        let offset = self.text.len();
        self.text.push_str(&other.text);
        let marks = other.marks.into_iter();
        self.marks
            .extend(marks.map(|(at, mark)| (offset + at, mark)));
        self
    }

    pub fn joined(separator: &str, parts: impl IntoIterator<Item = Self>) -> Self {
        let mut parts: Vec<_> = parts.into_iter().collect();
        while matches!(separator, " and " | " or ") && parts.len() > MAX_CONDITIONS {
            let groups = parts.chunks(MAX_CONDITIONS).map(|group| {
                let mut sql = Self::from("(");
                sql.append(Self::joined(separator, group.iter().cloned()));
                sql.push(")");
                sql
            });
            parts = groups.collect();
        }
        let mut sql = Self::default();
        for (index, part) in parts.into_iter().enumerate() {
            if index > 0 {
                sql.push(separator);
            }
            sql.append(part);
        }
        sql
    }

    pub fn starts_with(&self, alias: &str) -> bool {
        self.text
            .strip_prefix(alias)
            .is_some_and(|rest| rest.starts_with('.'))
    }

    pub fn render(&self, schema: Option<&str>) -> (String, Vec<Option<&str>>) {
        self.rendered(Dialect::Postgres, schema)
    }

    pub fn render_sqlite(&self) -> (String, Vec<Option<&str>>) {
        self.rendered(Dialect::Sqlite, None)
    }

    fn rendered(&self, dialect: Dialect, schema: Option<&str>) -> (String, Vec<Option<&str>>) {
        let mut rendered = Rendered {
            dialect,
            schema,
            text: String::with_capacity(self.text.len() + 4 * self.marks.len()),
            binds: Vec::new(),
        };
        rendered.write(self);
        (rendered.text, rendered.binds)
    }
}

struct Rendered<'s, 'n> {
    dialect: Dialect,
    schema: Option<&'n str>,
    text: String,
    binds: Vec<Option<&'s str>>,
}

impl<'s> Rendered<'s, '_> {
    fn write(&mut self, sql: &'s Sql) {
        let mut start = 0;
        for (at, mark) in &sql.marks {
            self.text.push_str(&sql.text[start..*at]);
            start = *at;
            match (mark, self.dialect) {
                (Mark::Bind(value), _) => self.bind(value.as_deref()),
                (Mark::Either(either), Dialect::Postgres) => self.write(&either[0]),
                (Mark::Either(either), Dialect::Sqlite) => self.write(&either[1]),
                (Mark::List(values, literal), Dialect::Postgres) => {
                    self.bind(Some(literal.get_or_init(|| array_literal(values))));
                }
                (Mark::List(values, _), Dialect::Sqlite) => {
                    for (index, value) in values.iter().enumerate() {
                        if index > 0 {
                            self.text.push_str(", ");
                        }
                        self.bind(value.as_deref());
                    }
                }
                (Mark::Schema, _) => {
                    if let Some(schema) = self.schema {
                        push_name(&mut self.text, schema);
                        self.text.push('.');
                    }
                }
            }
        }
        self.text.push_str(&sql.text[start..]);
    }

    fn bind(&mut self, value: Option<&'s str>) {
        self.binds.push(value);
        match self.dialect {
            Dialect::Postgres => {
                self.text.push('$');
                self.text.push_str(&self.binds.len().to_string());
            }
            Dialect::Sqlite => self.text.push('?'),
        }
    }
}

fn push_name(text: &mut String, name: &str) {
    text.push('"');
    text.push_str(&name.replace('"', "\"\""));
    text.push('"');
}

fn array_literal(items: &[Option<String>]) -> String {
    let mut literal = String::from("{");
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            literal.push(',');
        }
        match item {
            Some(item) => {
                literal.push('"');
                literal.push_str(&item.replace('\\', "\\\\").replace('"', "\\\""));
                literal.push('"');
            }
            None => literal.push_str("NULL"),
        }
    }
    literal.push('}');
    literal
}

pub fn value_text(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_i64().map_or_else(
            || js_number_to_string(number.as_f64().unwrap_or(f64::NAN)),
            |number| number.to_string(),
        ),
        value => value.to_string(),
    })
}

pub fn column_text(kind: &ColumnKind, value: &Value) -> Option<String> {
    match (kind, value) {
        (_, Value::Null) => None,
        (ColumnKind::Boolean, Value::Bool(value)) => Some(u8::from(*value).to_string()),
        (ColumnKind::Json | ColumnKind::Geometry, value) => Some(value.to_string()),
        (ColumnKind::Timestamp, Value::Number(number)) => {
            Some(js_date_string(number.as_f64().unwrap_or_default() as i64))
        }
        (_, value) => value_text(value),
    }
}

pub(crate) fn bind_column(sql: &mut Sql, column: &Column, value: &Value) {
    let text = column_text(&column.kind, value);
    match (&column.kind, value) {
        (ColumnKind::Geometry, _) if text.is_some() => {
            sql.either("ST_GeomFromGeoJSON(", "").bind(text);
            sql.either(")", "");
        }
        (ColumnKind::Text | ColumnKind::Varchar, Value::Array(items)) => {
            let items: Vec<_> = items.iter().map(value_text).collect();
            sql.bind_either(Some(array_literal(&items)), text);
        }
        (ColumnKind::Boolean, value) if !value.is_null() => {
            sql.bind_either(text, Some(u8::from(is_truthy(value)).to_string()));
        }
        (ColumnKind::Integer | ColumnKind::Serial, Value::Bool(value)) => {
            sql.bind_either(text, Some(u8::from(*value).to_string()));
        }
        (ColumnKind::Timestamp, Value::String(date)) => {
            let [mut postgres, mut sqlite] = [Sql::default(), Sql::default()];
            let text = text.filter(|text| !text.is_empty());
            postgres.bind(parse_date(date).map(js_date_string).or(text.clone()));
            sqlite.bind(text);
            sql.either(postgres, sqlite);
        }
        _ => {
            sql.bind(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_binds_after_joining() {
        let mut first = Sql::from("a = ");
        first.bind(Some("1".into()));
        let mut second = Sql::from("b = ");
        second.bind(None).push(" or c");
        let mut sql = Sql::from("select ");
        sql.name("x\"y")
            .push(" where ")
            .append(Sql::joined(" and ", [first, second]));
        assert_eq!(
            sql.render(None),
            (
                "select \"x\"\"y\" where a = $1 and b = $2 or c".into(),
                vec![Some("1"), None]
            )
        );
    }

    #[test]
    fn quotes_array_items() {
        let items = [Some("a\"b".into()), None, Some("c\\,d".into())];
        assert_eq!(array_literal(&items), r#"{"a\"b",NULL,"c\\,d"}"#);
    }
}
