use std::{borrow::Cow, mem};

use cargohold_contracts::{Document, Error, Result, Value, js_number};
use cargohold_js::{Js, is_space, stringify};
use indexmap::IndexSet;

const BOM: char = '\u{feff}';

pub(super) fn write(columns: &[String], rows: &[Document], is_first: bool) -> String {
    let mut text = String::new();
    if is_first {
        text.push(BOM);
        write_record(&mut text, columns.iter().map(|name| escape_formula(name)));
    }
    for row in rows {
        write_record(&mut text, columns.iter().map(|name| cell(row.get(name))));
    }
    text
}

fn write_record<'a>(text: &mut String, cells: impl Iterator<Item = Cow<'a, str>>) {
    for (index, cell) in cells.enumerate() {
        if index > 0 {
            text.push(',');
        }
        if cell.contains(['"', ',', '\n']) {
            text.push('"');
            text.push_str(&cell.replace('"', "\"\""));
            text.push('"');
        } else {
            text.push_str(&cell);
        }
    }
    text.push('\n');
}

fn cell(value: Option<&Value>) -> Cow<'_, str> {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => "".into(),
        Some(Value::Bool(true)) => "1".into(),
        Some(Value::String(text)) => escape_formula(text),
        Some(value @ Value::Number(_)) => value.to_text().into(),
        Some(value) => stringify(value).into(),
    }
}

fn escape_formula(text: &str) -> Cow<'_, str> {
    let is_formula = text
        .trim_start_matches(is_space)
        .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']);
    match is_formula || text.starts_with(['\t', '\r', '\n']) {
        true => format!("'{text}").into(),
        false => text.into(),
    }
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Document>,
}

pub(super) fn parse(data: &[u8]) -> Result<Table> {
    let text = decode(data);
    let mut parser = Parser {
        line: 1,
        ..Parser::default()
    };
    let mut rest = &*text;
    while let Some(letter) = rest.chars().next() {
        rest = parser.read(letter, &rest[letter.len_utf8()..])?;
    }
    parser.finish()
}

fn decode(data: &[u8]) -> Cow<'_, str> {
    if let Some(data) = data.strip_prefix(b"\xff\xfe") {
        let (units, _) = data.as_chunks();
        let units: Vec<_> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        return String::from_utf16_lossy(&units).into();
    }
    String::from_utf8_lossy(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data))
}

#[derive(Default)]
struct Parser {
    columns: Option<Vec<Option<String>>>,
    field: String,
    is_after_break: bool,
    is_escaped: bool,
    is_quoting: bool,
    line: usize,
    line_end: Option<&'static str>,
    record: Vec<Option<Value>>,
    rows: Vec<Document>,
    was_quoted: bool,
}

impl Parser {
    fn read<'a>(&mut self, letter: char, after: &'a str) -> Result<&'a str> {
        if mem::take(&mut self.is_after_break) {
            self.line += 1;
        }
        self.is_after_break = matches!(letter, '\r' | '\n');
        if !mem::take(&mut self.is_escaped) {
            if letter == '"' {
                self.read_quote(after)?;
                return Ok(after);
            }
            if !self.is_quoting {
                if let Some(after) = self.after_line_end(letter, after) {
                    self.end_record()?;
                    return Ok(after);
                }
                if letter == ',' {
                    self.end_field();
                    return Ok(after);
                }
            }
        }
        let is_content = self.is_quoting || !self.field.is_empty() || !is_space(letter);
        if is_content && !self.was_quoted {
            self.field.push(letter);
        } else if !is_space(letter) {
            return Err(invalid(format!(
                "Invalid Closing Quote: found non trimable byte after quote at line {}",
                self.line,
            )));
        }
        Ok(after)
    }

    fn read_quote(&mut self, after: &str) -> Result<()> {
        if !self.is_quoting {
            if !self.field.is_empty() {
                return Err(invalid(format!(
                    "Invalid Opening Quote: a quote is found on field {} at line {}, value is {}",
                    self.column(),
                    self.line,
                    stringify(&self.field),
                )));
            }
            self.is_quoting = true;
            return Ok(());
        }
        match after.chars().next() {
            Some('"') => self.is_escaped = true,
            Some(next) if next != ',' && next != '\0' && !is_space(next) => {
                return Err(invalid(format!(
                    "Invalid Closing Quote: got \"{}\" at line {} instead of delimiter, \
                     record delimiter, trimable character (if activated) or comment",
                    char::from(after.as_bytes()[0]),
                    self.line,
                )));
            }
            _ => {
                self.is_quoting = false;
                self.was_quoted = true;
            }
        }
        Ok(())
    }

    fn after_line_end<'a>(&mut self, letter: char, after: &'a str) -> Option<&'a str> {
        let line_end = *self.line_end.get_or_insert(match letter {
            '\r' if after.starts_with('\n') => "\r\n",
            '\r' => "\r",
            '\n' => "\n",
            _ => return None,
        });
        after.strip_prefix(line_end.strip_prefix(letter)?)
    }

    fn end_field(&mut self) {
        let mut field = mem::take(&mut self.field);
        if !mem::take(&mut self.was_quoted) {
            field.truncate(field.trim_end_matches(is_space).len());
        }
        self.record.push(cast(field));
    }

    fn end_record(&mut self) -> Result<()> {
        if !self.was_quoted && self.record.is_empty() && self.field.is_empty() {
            return Ok(());
        }
        self.end_field();
        let record = mem::take(&mut self.record);
        let Some(columns) = &self.columns else {
            let names = record.into_iter().enumerate().map(column_name);
            self.columns = Some(names.collect::<Result<_>>()?);
            return Ok(());
        };
        if record.len() != columns.len() {
            return Err(invalid(format!(
                "Invalid Record Length: columns length is {}, got {} on line {}",
                columns.len(),
                record.len(),
                self.line,
            )));
        }
        let cells = columns.iter().zip(record);
        let cells = cells.filter_map(|(name, value)| Some((name.clone()?, value?)));
        self.rows.push(cells.collect());
        Ok(())
    }

    fn finish(mut self) -> Result<Table> {
        if self.is_quoting {
            return Err(invalid(format!(
                "Quote Not Closed: the parsing is finished with an opening quote at line {}",
                self.line,
            )));
        }
        self.end_record()?;
        let columns: IndexSet<_> = self.columns.into_iter().flatten().flatten().collect();
        Ok(Table {
            columns: columns.into_iter().collect(),
            rows: self.rows,
        })
    }

    fn column(&self) -> String {
        let place = self.record.len();
        match self.columns.as_ref().map(|columns| columns.get(place)) {
            None => place.to_string(),
            Some(None) => "null".into(),
            Some(Some(None)) => "undefined".into(),
            Some(Some(Some(name))) => stringify(name),
        }
    }
}

fn invalid(message: String) -> Error {
    Error::internal(message)
}

fn cast(field: String) -> Option<Value> {
    Some(match field.as_str() {
        "" => return None,
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "NULL" => Value::Null,
        text if text.contains(',') => Value::String(field),
        text => {
            let number = text.to_number();
            let is_number = number.to_text() == text || text.contains('.');
            match number.is_finite() && is_number {
                true => js_number(number),
                false => Value::String(field),
            }
        }
    })
}

fn column_name((place, cell): (usize, Option<Value>)) -> Result<Option<String>> {
    match cell {
        None | Some(Value::Null | Value::Bool(false)) => Ok(None),
        Some(Value::String(name)) => Ok(Some(name)),
        Some(name @ Value::Number(_)) => Ok(Some(name.to_text())),
        Some(cell) => Err(invalid(format!(
            "Invalid column definition: expect a string or a literal object, got {cell} at position {place}"
        ))),
    }
}
