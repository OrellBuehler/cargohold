use cargohold_contracts::Value;

use crate::{Js, Prop};

pub fn addresses(value: impl Js) -> Vec<String> {
    let value = value.to_json().unwrap_or_default();
    match value.as_array() {
        Some(items) => items.iter().filter_map(address).collect(),
        None => address(&value).into_iter().collect(),
    }
}

fn address(value: &Value) -> Option<String> {
    let address = match value.as_object() {
        Some(_) => value.prop("address"),
        None => Some(value),
    };
    let address = address.filter(|address| address.is_truthy())?.to_text();
    Some(match value.prop("name").is_truthy() {
        true => format!("\"{}\" <{address}>", value.prop("name").to_text()),
        false => address,
    })
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn addresses_have_many_forms() {
        assert_eq!(addresses("a@b.ch"), ["a@b.ch"]);
        assert_eq!(addresses(None::<Value>), Vec::<String>::new());
        assert_eq!(
            addresses(json!(["a@b.ch", null, { "name": "A, B", "address": "c@d.ch" }])),
            ["a@b.ch", "\"A, B\" <c@d.ch>"]
        );
    }
}
