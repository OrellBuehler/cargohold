use cargohold_contracts::{Document, Error, Id, Result, Value, js_number};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Related<T> {
    Id(Id),
    Document(Box<T>),
}

impl<T> Related<T> {
    pub fn document(&self) -> Option<&T> {
        match self {
            Self::Id(_) => None,
            Self::Document(document) => Some(document),
        }
    }
}

fn whole(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().map(whole).collect(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => js_number(float),
            _ => number.into(),
        },
        Value::Object(document) => {
            let entries = document.into_iter();
            Value::Object(entries.map(|(key, value)| (key, whole(value))).collect())
        }
        value => value,
    }
}

pub fn from_document<T: DeserializeOwned>(document: Document) -> Result<T> {
    Ok(serde_json::from_value(document.into())?)
}

pub fn to_document<T: Serialize>(value: &T) -> Result<Document> {
    match whole(serde_json::to_value(value)?) {
        Value::Object(document) => Ok(document),
        _ => Err(Error::internal("Only a struct can become a document.")),
    }
}
