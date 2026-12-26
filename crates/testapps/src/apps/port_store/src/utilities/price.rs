use std::sync::LazyLock;

use cargohold::{Value, json};

pub fn tax_rates() -> &'static Value {
    static TAX_RATES: LazyLock<Value> = LazyLock::new(|| json!({ "CH": 8.1, "DE": 19, "AT": 20 }));
    &TAX_RATES
}
