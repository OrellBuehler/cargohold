use std::hash::{BuildHasher, RandomState};

use cargohold::{DefaultValueArgs, Value};

pub fn prefix_default_value(_: DefaultValueArgs) -> Value {
    let random = RandomState::new().hash_one(0) as u32;
    format!("doc-{random:08x}").into()
}
