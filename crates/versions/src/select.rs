use cargohold_contracts::{FlattenedField, Select, Value};
use cargohold_query::add_virtual_relations;

pub(crate) fn with_virtual_relations(
    fields: &[FlattenedField],
    select: Option<Select>,
) -> Option<Select> {
    let mut select = select?;
    if let Some(Value::Object(version)) = select.0.get_mut("version") {
        let own = Select(std::mem::take(version));
        *version = add_virtual_relations(fields, Some(own))
            .unwrap_or_default()
            .0;
    }
    Some(select)
}

pub(crate) fn select_in_version(select: Option<&Select>) -> Option<Select> {
    match select?.0.get("version") {
        Some(Value::Object(version)) => Some(Select(version.clone())),
        _ => None,
    }
}
