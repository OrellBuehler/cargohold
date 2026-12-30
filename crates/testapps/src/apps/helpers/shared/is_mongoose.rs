use std::sync::LazyLock;

use cargohold::{Value, json};

pub fn mongoose_list() -> &'static Value {
    static MONGOOSE_LIST: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "cosmosdb",
            "documentdb",
            "firestore",
            "mongodb",
            "mongodb-atlas"
        ])
    });
    &MONGOOSE_LIST
}
