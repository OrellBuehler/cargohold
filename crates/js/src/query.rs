use cargohold_contracts::{Joins, Populate, Result, Select};

use crate::Js;

pub fn joins_of(value: impl Js) -> Result<Option<Joins>> {
    let value = value.to_json().filter(|value| !value.is_null());
    Ok(value.map(serde_json::from_value).transpose()?)
}

pub fn populate_of(value: impl Js) -> Option<Populate> {
    let selects = value.object()?.into_iter();
    let selects = selects.filter_map(|(slug, select)| Some((slug, select_of(select)?)));
    Some(selects.collect())
}

pub fn select_of(value: impl Js) -> Option<Select> {
    value.object().map(Select)
}
