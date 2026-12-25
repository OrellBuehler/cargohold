use cargohold_contracts::{
    Error, Operator, Result, Value, js_date_string, js_number_to_string, json,
};
use jiff::{ToSpan, civil::Date, fmt::temporal::DateTimeParser};

use crate::{
    schema::{Column, ColumnDefault, ColumnKind},
    sql::{Sql, bind_column, value_text},
};

pub(crate) const MAX_BINDS: usize = 32_766;

const NOW: &str = "(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))";

pub(crate) fn default_value(column: &Column, is_v7: bool) -> Result<Sql> {
    let mut sql = Sql::default();
    match &column.default {
        _ if column.primary_key && column.kind == ColumnKind::Uuid => {
            sql.bind(Some(new_uuid(is_v7)?));
        }
        Some(ColumnDefault::RandomUuid) => {
            sql.bind(Some(new_uuid(false)?));
        }
        Some(ColumnDefault::Now) => {
            sql.push(NOW);
        }
        Some(ColumnDefault::Sql(expression)) => {
            sql.push("(").push(expression).push(")");
        }
        Some(ColumnDefault::Value(value)) => bind_column(&mut sql, column, value),
        None => {
            sql.push("null");
        }
    }
    Ok(sql)
}

pub(crate) fn day_start(day: &str, days: i64, timezone: &str) -> Option<String> {
    let timezone = DateTimeParser::new().parse_time_zone(timezone).ok()?;
    let day = day.parse::<Date>().ok()?.checked_add(days.days()).ok()?;
    let start = timezone.to_timestamp(day.at(0, 0, 0, 0)).ok()?;
    Some(js_date_string(start.as_millisecond()))
}

pub(crate) fn matches_rows(column: Sql, storage: &str, any_row: char) -> Sql {
    let mut pattern = String::with_capacity(storage.len());
    for character in storage.chars() {
        match character {
            '*' | '?' | '[' => pattern.push_str(&format!("[{character}]")),
            character if character == any_row => pattern.push_str("[0-9]*"),
            character => pattern.push(character),
        }
    }
    let dots = storage.matches('.').count();
    let mut sql = column.clone();
    sql.push(" glob ").bind(Some(pattern)).push(" and length(");
    sql.append(column.clone()).push(") - length(replace(");
    sql.append(column).push(&format!(", '.', '')) = {dots}"));
    sql
}

fn json_rows(column: &Sql, segments: &[String]) -> (Sql, String) {
    let mut paths = vec![String::from("$")];
    for segment in segments {
        let is_index = segment.bytes().all(|byte| byte.is_ascii_digit());
        match paths.last_mut() {
            Some(path) if is_index => path.push_str(&format!("[{segment}]")),
            _ => paths.push(format!("$.\"{segment}\"")),
        }
    }
    let mut document = column.clone();
    let rows = paths.iter().enumerate().map(|(index, path)| {
        let mut sql = Sql::from("json_each(case json_type(");
        sql.append(document.clone()).push(&format!(", '{path}')"));
        sql.push(" when 'object' then json_array(");
        sql.append(document.clone()).push(&format!(" -> '{path}')"));
        sql.push(" else ").append(document.clone());
        sql.push(&format!(" -> '{path}' end) j{index}"));
        let nested = format!("(case j{index}.type when 'object' then j{index}.value end)");
        document = nested.as_str().into();
        sql
    });
    (Sql::joined(", ", rows), format!("j{}", paths.len() - 1))
}

pub(crate) fn json_condition(
    column: &Sql,
    segments: &[String],
    operator: Operator,
    value: &Value,
    list: Option<Vec<Value>>,
) -> Option<Sql> {
    let (rows, row) = json_rows(column, segments);
    let exists = |filter: Sql| {
        let mut sql = Sql::from("exists (select 1 from ");
        sql.append(rows.clone()).push(" where ").append(filter);
        sql.push(")");
        sql
    };
    let not = |condition: Sql| {
        let mut sql = Sql::from("not ");
        sql.append(condition);
        sql
    };
    let is_set = || Sql::from(format!("{row}.type <> 'null'").as_str());
    let compared = |symbol: &str, value: &Value| -> Sql {
        let mut sql = Sql::from("(");
        match value {
            Value::Null => sql.push(&format!("{row}.type = 'null'")),
            Value::Bool(value) => sql.push(&format!("{row}.type = '{value}'")),
            Value::Number(number) => sql.push(&format!(
                "{row}.type in ('integer', 'real') and {row}.value {symbol} {}",
                js_number_to_string(number.as_f64().unwrap_or(f64::NAN))
            )),
            Value::String(text) => sql
                .push(&format!("{row}.type = 'text' and {row}.value {symbol} "))
                .bind(Some(text.clone())),
            _ => sql.push("false"),
        };
        sql.push(")");
        sql
    };
    let different = |value: &Value| {
        let mut sql = is_set();
        if !value.is_null() {
            sql.push(" and ").append(not(compared("=", value)));
        }
        sql
    };
    let like = || {
        let mut sql = is_set();
        let text = value_text(value).unwrap_or_else(|| "null".into());
        sql.push(&format!(" and {row}.value like "));
        sql.bind(Some(format!("%{text}%")));
        sql
    };
    let symbol = match operator {
        Operator::GreaterThan => ">",
        Operator::GreaterThanEqual => ">=",
        Operator::LessThan => "<",
        Operator::LessThanEqual => "<=",
        _ => "=",
    };
    Some(match operator {
        Operator::Exists if value == true || value == "true" => exists(is_set()),
        Operator::Exists => not(exists(is_set())),
        Operator::NotEquals => exists(different(value)),
        Operator::In | Operator::All => {
            let conditions: Vec<_> = list?.iter().map(|value| compared("=", value)).collect();
            if conditions.is_empty() {
                return Some("false".into());
            }
            let mut sql = Sql::from("(");
            sql.append(Sql::joined(" or ", conditions)).push(")");
            exists(sql)
        }
        Operator::NotIn => {
            let conditions: Vec<_> = list?.iter().map(|value| exists(different(value))).collect();
            if conditions.is_empty() {
                return Some("true".into());
            }
            let mut sql = Sql::from("(");
            sql.append(Sql::joined(" and ", conditions)).push(")");
            sql
        }
        Operator::Like | Operator::Contains => exists(like()),
        Operator::NotLike => not(exists(like())),
        Operator::Within | Operator::Intersects | Operator::Near => return None,
        _ => exists(compared(symbol, value)),
    })
}

pub(crate) fn point_text(value: &Value) -> String {
    match value {
        Value::Array(_) => json!({ "type": "Point", "coordinates": value }).to_string(),
        value => value.to_string(),
    }
}

pub(crate) fn new_uuid(is_v7: bool) -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| Error::internal(error.to_string()))?;
    let mut version = 0x40;
    if is_v7 {
        let now = jiff::Timestamp::now().as_microsecond();
        let milliseconds = (now / 1000).to_be_bytes();
        bytes[..6].copy_from_slice(&milliseconds[2..]);
        let fraction = now % 1000 * 4096 / 1000;
        let [.., high, low] = fraction.to_be_bytes();
        bytes[6] = high;
        bytes[7] = low;
        version = 0x70;
    }
    bytes[6] = bytes[6] & 0x0f | version;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let mut id = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            id.push('-');
        }
        id.push_str(&format!("{byte:02x}"));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_days_in_their_time_zone() {
        let start = |day, days, zone| day_start(day, days, zone);
        assert_eq!(
            start("2024-03-31", 0, "Europe/Zurich").as_deref(),
            Some("2024-03-30T23:00:00.000Z")
        );
        assert_eq!(
            start("2024-03-31", 1, "Europe/Zurich").as_deref(),
            Some("2024-03-31T22:00:00.000Z")
        );
        assert_eq!(
            start("2024-02-28", 1, "+05:30").as_deref(),
            Some("2024-02-28T18:30:00.000Z")
        );
        assert_eq!(start("2024-02-28", 0, "nowhere"), None);
    }

    #[test]
    fn makes_ids_of_both_versions() -> Result<()> {
        let id = new_uuid(false)?;
        assert_eq!((id.len(), &id[14..15]), (36, "4"));
        let first = new_uuid(true)?;
        std::thread::sleep(std::time::Duration::from_millis(1));
        let second = new_uuid(true)?;
        assert_eq!(&first[14..15], "7");
        assert!(first < second);
        Ok(())
    }
}
