use cargohold_contracts::{Id, Value, js_date_string, js_number, js_number_to_string};
use cargohold_fields::{js::to_number, parse_date};
use mongodb::bson::{Bson, DateTime, Document, oid::ObjectId};

use crate::schema::{IdKind, Kind, Related};

pub(crate) fn number_to_bson(number: f64) -> Bson {
    let is_int32 = number.fract() == 0.0
        && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number)
        && !(number == 0.0 && number.is_sign_negative());
    if is_int32 {
        Bson::Int32(number as i32)
    } else {
        Bson::Double(number)
    }
}

pub(crate) fn to_bson(value: Value) -> Bson {
    match value {
        Value::Null => Bson::Null,
        Value::Bool(value) => Bson::Boolean(value),
        Value::Number(number) => number_to_bson(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => Bson::String(text),
        Value::Array(items) => Bson::Array(items.into_iter().map(to_bson).collect()),
        Value::Object(object) => Bson::Document(to_document(object)),
    }
}

pub(crate) fn to_document(object: cargohold_contracts::Document) -> Document {
    let entries = object.into_iter();
    entries.map(|(key, value)| (key, to_bson(value))).collect()
}

pub(crate) fn from_bson(value: Bson) -> Value {
    match value {
        Bson::Null | Bson::Undefined => Value::Null,
        Bson::Boolean(value) => Value::Bool(value),
        Bson::Int32(number) => number.into(),
        Bson::Int64(number) => js_number(number as f64),
        Bson::Double(number) => js_number(number),
        Bson::String(text) | Bson::Symbol(text) => Value::String(text),
        Bson::ObjectId(id) => Value::String(id.to_hex()),
        Bson::DateTime(date) => Value::String(js_date_string(date.timestamp_millis())),
        Bson::Array(items) => items.into_iter().map(from_bson).collect(),
        Bson::Document(document) => Value::Object(from_document(document)),
        other => serde_json::to_value(other).unwrap_or_default(),
    }
}

pub(crate) fn from_document(document: Document) -> cargohold_contracts::Document {
    let entries = document.into_iter();
    entries
        .map(|(key, value)| (key, from_bson(value)))
        .collect()
}

pub(crate) fn object_id(text: &str) -> Option<ObjectId> {
    ObjectId::parse_str(text).ok()
}

pub(crate) fn date(milliseconds: i64) -> Bson {
    Bson::DateTime(DateTime::from_millis(milliseconds))
}

fn cast_date(value: &Value) -> Option<Bson> {
    let milliseconds = match value {
        Value::String(text) if text.is_empty() => return Some(Bson::Null),
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => {
            let number = to_number(value);
            if number >= 275_761.0 || number < -271_820.0 {
                number
            } else {
                parse_date(text)? as f64
            }
        }
        _ => return None,
    };
    let is_valid = milliseconds.abs() <= 8.64e15;
    is_valid.then(|| date(milliseconds.trunc() as i64))
}

fn cast_number(value: &Value) -> Option<Bson> {
    match value {
        Value::String(text) if text.is_empty() => Some(Bson::Null),
        Value::String(_) | Value::Bool(_) | Value::Number(_) => {
            let number = to_number(value);
            (!number.is_nan()).then(|| number_to_bson(number))
        }
        _ => None,
    }
}

fn cast_big_int(value: &Value) -> Option<Bson> {
    let number = match value {
        Value::String(text) if text.is_empty() => return Some(Bson::Null),
        Value::String(text) => return text.trim().parse().ok().map(Bson::Int64),
        Value::Number(number) => match number.as_i64() {
            Some(number) => return Some(Bson::Int64(number)),
            None => number.as_f64()?,
        },
        _ => return None,
    };
    let is_whole = number.fract() == 0.0 && number.abs() < i64::MAX as f64;
    is_whole.then_some(Bson::Int64(number as i64))
}

fn cast_text(value: &Value) -> Option<Bson> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => js_number_to_string(number.as_f64()?),
        Value::Object(object) => object.get("_id")?.as_str()?.into(),
        _ => return None,
    };
    Some(Bson::String(text))
}

fn cast_bool(value: &Value) -> Option<Bson> {
    let is_true = match value {
        Value::Bool(value) => *value,
        Value::Number(number) => match number.as_f64()? {
            1.0 => true,
            0.0 => false,
            _ => return None,
        },
        Value::String(text) => match text.as_str() {
            "true" | "1" | "yes" => true,
            "false" | "0" | "no" => false,
            _ => return None,
        },
        _ => return None,
    };
    Some(Bson::Boolean(is_true))
}

impl IdKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::BigInt => "BigInt",
            Self::Number => "Number",
            Self::ObjectId => "ObjectId",
            Self::Text => "string",
        }
    }

    pub fn cast(self, value: &Value) -> Option<Bson> {
        if value.is_null() {
            return Some(Bson::Null);
        }
        match self {
            Self::BigInt => cast_big_int(value),
            Self::Number => cast_number(value),
            Self::ObjectId => {
                let text = match value {
                    Value::Object(object) => object.get("_id")?.as_str()?,
                    value => value.as_str()?,
                };
                object_id(text).map(Bson::ObjectId)
            }
            Self::Text => cast_text(value),
        }
    }

    pub fn of(self, id: &Id) -> Option<Bson> {
        self.cast(&id.clone().into())
    }
}

impl Related {
    pub fn only(&self) -> Option<IdKind> {
        if self.is_polymorphic {
            return None;
        }
        self.ids.values().next().copied()
    }
}

impl Kind {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Bool => "Boolean",
            Self::Date => "date",
            Self::Json => "Mixed",
            Self::Number => "Number",
            Self::Text { .. } => "string",
            Self::Related(related) => related.only().map_or("Mixed", IdKind::name),
            Self::Group(_) | Self::Point | Self::Join => "Object",
            Self::Rows(_) | Self::Blocks(_) => "Embedded",
        }
    }

    pub fn cast(&self, value: &Value) -> Option<Bson> {
        if value.is_null() {
            return Some(Bson::Null);
        }
        match self {
            Self::Bool => cast_bool(value),
            Self::Date => cast_date(value),
            Self::Number => cast_number(value),
            Self::Text { .. } => cast_text(value),
            Self::Related(related) => match related.only() {
                Some(kind) => kind.cast(value),
                None => Some(to_bson(value.clone())),
            },
            _ => Some(to_bson(value.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn numbers_are_stored_like_the_javascript_driver_stores_them() {
        for (value, expected) in [
            (json!(5), Bson::Int32(5)),
            (json!(5.0), Bson::Int32(5)),
            (json!(5.5), Bson::Double(5.5)),
            (json!(-0.0), Bson::Double(-0.0)),
            (json!(2_147_483_648_i64), Bson::Double(2_147_483_648.0)),
            (json!("7"), Bson::Int32(7)),
            (json!(""), Bson::Null),
            (json!(true), Bson::Int32(1)),
        ] {
            assert_eq!(Kind::Number.cast(&value), Some(expected), "{value}");
        }
        assert_eq!(Kind::Number.cast(&json!("x")), None);
        assert_eq!(Kind::Number.cast(&json!([1])), None);
    }

    #[test]
    fn values_are_converted_to_the_type_of_the_field() {
        let text = Kind::Text { options: vec![] };
        assert_eq!(text.cast(&json!(1.50)), Some("1.5".into()));
        assert_eq!(text.cast(&json!(false)), Some("false".into()));
        assert_eq!(text.cast(&json!({ "a": 1 })), None);
        assert_eq!(Kind::Bool.cast(&json!("yes")), Some(true.into()));
        assert_eq!(Kind::Bool.cast(&json!("")), None);
        assert_eq!(Kind::Date.cast(&json!("")), Some(Bson::Null));
        assert_eq!(
            Kind::Date.cast(&json!("2024")),
            Some(date(1_704_067_200_000))
        );
        assert_eq!(
            Kind::Date.cast(&json!("1704067200000")),
            Some(date(1_704_067_200_000))
        );
        assert_eq!(Kind::Date.cast(&json!(true)), None);
        let id = "507f1f77bcf86cd799439011";
        assert!(IdKind::ObjectId.cast(&json!(id)).is_some());
        assert_eq!(IdKind::ObjectId.cast(&json!("abc")), None);
        assert_eq!(IdKind::BigInt.cast(&json!("12")), Some(Bson::Int64(12)));
    }

    #[test]
    fn stored_values_read_as_json() {
        let id = object_id("507f1f77bcf86cd799439011").unwrap();
        let stored = mongodb::bson::doc! {
            "id": id, "date": DateTime::from_millis(0), "long": 5_i64, "whole": 2.0, "list": [null],
        };
        assert_eq!(
            Value::Object(from_document(stored)),
            json!({
                "id": "507f1f77bcf86cd799439011", "date": "1970-01-01T00:00:00.000Z",
                "long": 5, "whole": 2, "list": [null],
            })
        );
    }
}
