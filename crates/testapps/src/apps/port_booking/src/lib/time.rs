use std::sync::LazyLock;

use cargohold::{Value, json};

pub fn weekday_names() -> &'static Value {
    static WEEKDAY_NAMES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ])
    });
    &WEEKDAY_NAMES
}
