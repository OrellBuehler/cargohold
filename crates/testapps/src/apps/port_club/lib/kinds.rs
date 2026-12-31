use std::sync::LazyLock;

use cargohold::{Value, json};

pub fn kinds() -> &'static Value {
    static KINDS: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "shirt": { "sizes": ["size 1", "size 2", "size 3"] },
            "ball": { "sizes": ["any"] },
        })
    });
    &KINDS
}
