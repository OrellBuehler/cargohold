use cargohold::{Document, Value, js::Assign};

pub fn later(data: &Document) -> Option<Value> {
    Some(Value::from(data.clone().with("isLater", true)))
}
