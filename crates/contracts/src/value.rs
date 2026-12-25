use std::{fmt, sync::Arc, sync::LazyLock};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub type Document = Map<String, Value>;

#[macro_export]
macro_rules! document {
    ($($body:tt)*) => {
        match $crate::json!({ $($body)* }) {
            $crate::Value::Object(document) => document,
            _ => unreachable!(),
        }
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Number(i64),
    Text(String),
}

impl Id {
    pub fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Number(number) => number.as_i64().map(Self::Number),
            Value::String(text) => Some(Self::Text(text.clone())),
            _ => None,
        }
    }
}

impl Default for Id {
    fn default() -> Self {
        Self::Number(0)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => number.fmt(f),
            Self::Text(text) => text.fmt(f),
        }
    }
}

impl From<i64> for Id {
    fn from(id: i64) -> Self {
        Self::Number(id)
    }
}

impl From<i32> for Id {
    fn from(id: i32) -> Self {
        Self::Number(id.into())
    }
}

impl From<String> for Id {
    fn from(id: String) -> Self {
        Self::Text(id)
    }
}

impl From<&str> for Id {
    fn from(id: &str) -> Self {
        Self::Text(id.into())
    }
}

impl From<&Id> for Id {
    fn from(id: &Id) -> Self {
        id.clone()
    }
}

impl From<Id> for Value {
    fn from(id: Id) -> Self {
        match id {
            Id::Number(number) => number.into(),
            Id::Text(text) => text.into(),
        }
    }
}

pub trait DocumentExt {
    fn id(&self) -> Option<Id>;
    fn text(&self, key: &str) -> Option<&str>;
    fn at(&self, path: &str) -> Option<&Value>;
}

impl DocumentExt for Document {
    fn id(&self) -> Option<Id> {
        self.get("id").and_then(Id::from_value)
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }

    fn at(&self, path: &str) -> Option<&Value> {
        let mut segments = path.split('.');
        let mut value = self.get(segments.next()?)?;
        for segment in segments {
            value = match value {
                Value::Object(object) => object.get(segment)?,
                Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PathSegment {
    Index(usize),
    Key(String),
}

impl fmt::Display for PathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Index(index) => index.fmt(f),
            Self::Key(key) => key.fmt(f),
        }
    }
}

impl From<usize> for PathSegment {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl From<&str> for PathSegment {
    fn from(key: &str) -> Self {
        Self::Key(key.into())
    }
}

#[derive(Clone, Debug)]
pub struct DocumentRef {
    root: Arc<Document>,
    path: Arc<[PathSegment]>,
}

impl DocumentRef {
    pub fn new(root: Arc<Document>) -> Self {
        Self::at_path(root, [])
    }

    pub fn at_path(root: Arc<Document>, path: impl IntoIterator<Item = PathSegment>) -> Self {
        Self {
            root,
            path: path.into_iter().collect(),
        }
    }

    pub fn root(&self) -> &Arc<Document> {
        &self.root
    }

    pub fn path(&self) -> &[PathSegment] {
        &self.path
    }

    pub fn is_missing(&self) -> bool {
        self.resolve().is_none()
    }

    fn resolve(&self) -> Option<&Document> {
        let (first, rest) = match self.path.split_first() {
            Some((PathSegment::Key(first), rest)) => (first, rest),
            Some((PathSegment::Index(_), _)) => return None,
            None => return Some(&self.root),
        };
        let mut value = self.root.get(first)?;
        for segment in rest {
            value = match segment {
                PathSegment::Key(key) => value.get(key)?,
                PathSegment::Index(index) => value.get(index)?,
            };
        }
        value.as_object()
    }
}

impl std::ops::Deref for DocumentRef {
    type Target = Document;

    fn deref(&self) -> &Document {
        static EMPTY: LazyLock<Document> = LazyLock::new(Document::new);
        self.resolve().unwrap_or(&EMPTY)
    }
}

impl From<Document> for DocumentRef {
    fn from(document: Document) -> Self {
        Self::new(Arc::new(document))
    }
}

pub fn js_number(number: f64) -> Value {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
        Value::from(number as i64)
    } else {
        serde_json::Number::from_f64(number).map_or(Value::Null, Value::Number)
    }
}

pub fn js_number_to_string(number: f64) -> String {
    if number.is_nan() {
        return "NaN".into();
    }
    if number.is_infinite() {
        return if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .into();
    }
    if number == 0.0 {
        return "0".into();
    }
    let sign = if number < 0.0 { "-" } else { "" };
    let scientific = format!("{:e}", number.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits = mantissa.replace('.', "");
    let point = exponent.parse::<i32>().unwrap_or(0) + 1;
    let count = digits.len() as i32;
    let text = if (count..=21).contains(&point) {
        format!("{digits}{}", "0".repeat((point - count) as usize))
    } else if (1..=21).contains(&point) {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    } else if (-5..=0).contains(&point) {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        let exponent = point - 1;
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let plus = if exponent > 0 { "+" } else { "" };
        format!("{first}{dot}{rest}e{plus}{exponent}")
    };
    format!("{sign}{text}")
}

struct JavaScriptNumbers;

impl serde_json::ser::Formatter for JavaScriptNumbers {
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        writer.write_all(js_number_to_string(value).as_bytes())
    }
}

pub fn to_json(value: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    let mut json = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut json,
        JavaScriptNumbers,
    ))?;
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_like_javascript() {
        for (number, expected) in [
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1.2345e25, "1.2345e+25"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.5e-10, "1.5e-10"),
            (-0.0, "0"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
        ] {
            assert_eq!(js_number_to_string(number), expected);
        }
    }

    #[test]
    fn whole_numbers_are_integers() {
        assert_eq!(js_number(3.0), serde_json::json!(3));
        assert_eq!(js_number(3.5), serde_json::json!(3.5));
        assert_eq!(js_number(f64::NAN), Value::Null);
        assert_eq!(
            to_json(&serde_json::json!({"b": 1e21, "a": 2.0})).unwrap(),
            br#"{"b":1e+21,"a":2}"#
        );
    }

    #[test]
    fn document_ref_follows_its_path() {
        let data = document! { "items": [{ "title": "a" }] };
        let item = DocumentRef::at_path(Arc::new(data), ["items".into(), 0.into()]);
        assert_eq!(item.text("title"), Some("a"));
        assert_eq!(item.root().at("items.0.title"), item.get("title"));
        let missing = DocumentRef::at_path(item.root().clone(), ["items".into(), 1.into()]);
        assert!(missing.is_missing() && missing.is_empty());
    }
}
