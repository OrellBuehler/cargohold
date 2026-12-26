use std::env;

use cargohold_contracts::{Document, Value};

pub fn node_env() -> String {
    let own = env::var("NODE_ENV").ok().filter(|mode| !mode.is_empty());
    own.unwrap_or_else(|| match cfg!(debug_assertions) {
        true => "development".into(),
        false => "production".into(),
    })
}

pub fn environment() -> Document {
    let variables = env::vars_os().filter_map(|(name, value)| {
        let value: Value = value.into_string().ok()?.into();
        Some((name.into_string().ok()?, value))
    });
    let mut variables: Document = variables.collect();
    variables.insert("NODE_ENV".into(), node_env().into());
    variables
}
