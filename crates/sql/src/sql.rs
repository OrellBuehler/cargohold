use cargohold_contracts::{Value, js_date_string, js_number_to_string};

use crate::schema::{Column, ColumnKind};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sql {
    text: String,
    binds: Vec<(usize, Option<String>)>,
}

impl From<&str> for Sql {
    fn from(text: &str) -> Self {
        Self {
            text: text.into(),
            binds: Vec::new(),
        }
    }
}

impl Sql {
    pub fn value(value: &Value) -> Self {
        let mut sql = Self::default();
        sql.bind(match value {
            Value::Array(values) => Some(array_literal(values.iter().map(value_text))),
            value => value_text(value),
        });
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
        self.text.push('"');
        self.text.push_str(&name.replace('"', "\"\""));
        self.text.push('"');
        self
    }

    pub fn column(&mut self, table: &str, column: &str) -> &mut Self {
        self.name(table).push(".").name(column)
    }

    pub fn bind(&mut self, value: Option<String>) -> &mut Self {
        self.binds.push((self.text.len(), value));
        self
    }

    pub fn append(&mut self, other: Self) -> &mut Self {
        let offset = self.text.len();
        self.text.push_str(&other.text);
        self.binds.extend(
            other
                .binds
                .into_iter()
                .map(|(at, value)| (offset + at, value)),
        );
        self
    }

    pub fn joined(separator: &str, parts: impl IntoIterator<Item = Self>) -> Self {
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

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn render(&self) -> (String, Vec<Option<&str>>) {
        let mut text = String::with_capacity(self.text.len() + 4 * self.binds.len());
        let mut start = 0;
        for (index, (at, _)) in self.binds.iter().enumerate() {
            text.push_str(&self.text[start..*at]);
            text.push('$');
            text.push_str(&(index + 1).to_string());
            start = *at;
        }
        text.push_str(&self.text[start..]);
        let binds = self.binds.iter().map(|(_, value)| value.as_deref());
        (text, binds.collect())
    }
}

pub fn array_literal(items: impl IntoIterator<Item = Option<String>>) -> String {
    let mut literal = String::from("{");
    for (index, item) in items.into_iter().enumerate() {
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
        (ColumnKind::Json | ColumnKind::Geometry, value) => Some(value.to_string()),
        (ColumnKind::Timestamp, Value::Number(number)) => {
            Some(js_date_string(number.as_f64().unwrap_or_default() as i64))
        }
        (_, value) => value_text(value),
    }
}

pub(crate) fn bind_column(sql: &mut Sql, column: &Column, value: &Value) {
    let text = column_text(&column.kind, value);
    if column.kind == ColumnKind::Geometry && text.is_some() {
        sql.push("ST_GeomFromGeoJSON(").bind(text).push(")");
    } else {
        sql.bind(text);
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
            sql.render(),
            (
                "select \"x\"\"y\" where a = $1 and b = $2 or c".into(),
                vec![Some("1"), None]
            )
        );
    }

    #[test]
    fn quotes_array_items() {
        let items = [Some("a\"b".into()), None, Some("c\\,d".into())];
        assert_eq!(array_literal(items), r#"{"a\"b",NULL,"c\\,d"}"#);
    }
}
