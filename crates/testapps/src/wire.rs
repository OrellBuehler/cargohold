use cargohold::{Document, Value};

pub fn from_wire(value: Value) -> Option<Value> {
    match value {
        Value::Object(mut object) => {
            if object.contains_key("$undefined") {
                return None;
            }
            if let Some(value) = ["$date", "$number"]
                .iter()
                .find_map(|key| object.shift_remove(*key))
            {
                return Some(value);
            }
            Some(Value::Object(document_from_wire(object)))
        }
        Value::Array(items) => Some(
            items
                .into_iter()
                .map(|item| from_wire(item).unwrap_or_default())
                .collect(),
        ),
        value => Some(value),
    }
}

pub fn document_from_wire(object: Document) -> Document {
    object
        .into_iter()
        .filter_map(|(key, value)| match key.as_str() {
            "_transforms" if value.get("$undefined").is_none() => Some((key, value)),
            _ => Some((key, from_wire(value)?)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use cargohold::json;

    use super::*;

    #[test]
    fn special_values_are_read() {
        assert_eq!(from_wire(json!({ "$undefined": true })), None);
        assert_eq!(
            from_wire(json!({
                "gone": { "$undefined": true },
                "list": [{ "$undefined": true }, { "$number": "NaN" }],
                "day": { "$date": "2020-01-01T00:00:00.000Z" },
                "_transforms": { "own": { "$number": "NaN" } },
            })),
            Some(json!({
                "list": [null, "NaN"],
                "day": "2020-01-01T00:00:00.000Z",
                "_transforms": { "own": { "$number": "NaN" } },
            }))
        );
    }
}
