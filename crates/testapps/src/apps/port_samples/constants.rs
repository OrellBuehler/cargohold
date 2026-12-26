use std::sync::LazyLock;

use cargohold::{Value, json};

pub fn colors() -> &'static Value {
    static COLORS: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "a": { "hex": "#f00", "names": ["red", "rouge"] },
            "b": { "hex": "#00f", "names": ["blue", "bleu"] },
        })
    });
    &COLORS
}

pub fn size() -> &'static Value {
    static SIZE: LazyLock<Value> = LazyLock::new(|| json!({ "Small": "a", "Large": "b" }));
    &SIZE
}

pub fn rows() -> &'static Value {
    static ROWS: LazyLock<Value> = LazyLock::new(|| {
        Value::Array(vec![
            json!({ "id": 0, "label": "Row 0" }),
            json!({ "id": 1, "label": "Row 1" }),
            json!({ "id": 2, "label": "Row 2" }),
            json!({ "id": 3, "label": "Row 3" }),
            json!({ "id": 4, "label": "Row 4" }),
            json!({ "id": 5, "label": "Row 5" }),
            json!({ "id": 6, "label": "Row 6" }),
            json!({ "id": 7, "label": "Row 7" }),
            json!({ "id": 8, "label": "Row 8" }),
            json!({ "id": 9, "label": "Row 9" }),
            json!({ "id": 10, "label": "Row 10" }),
            json!({ "id": 11, "label": "Row 11" }),
            json!({ "id": 12, "label": "Row 12" }),
            json!({ "id": 13, "label": "Row 13" }),
            json!({ "id": 14, "label": "Row 14" }),
            json!({ "id": 15, "label": "Row 15" }),
            json!({ "id": 16, "label": "Row 16" }),
            json!({ "id": 17, "label": "Row 17" }),
            json!({ "id": 18, "label": "Row 18" }),
            json!({ "id": 19, "label": "Row 19" }),
            json!({ "id": 20, "label": "Row 20" }),
            json!({ "id": 21, "label": "Row 21" }),
            json!({ "id": 22, "label": "Row 22" }),
            json!({ "id": 23, "label": "Row 23" }),
            json!({ "id": 24, "label": "Row 24" }),
            json!({ "id": 25, "label": "Row 25" }),
            json!({ "id": 26, "label": "Row 26" }),
            json!({ "id": 27, "label": "Row 27" }),
            json!({ "id": 28, "label": "Row 28" }),
            json!({ "id": 29, "label": "Row 29" }),
            json!({ "id": 30, "label": "Row 30" }),
            json!({ "id": 31, "label": "Row 31" }),
            json!({ "id": 32, "label": "Row 32" }),
            json!({ "id": 33, "label": "Row 33" }),
            json!({ "id": 34, "label": "Row 34" }),
            json!({ "id": 35, "label": "Row 35" }),
            json!({ "id": 36, "label": "Row 36" }),
            json!({ "id": 37, "label": "Row 37" }),
            json!({ "id": 38, "label": "Row 38" }),
            json!({ "id": 39, "label": "Row 39" }),
            json!({ "id": 40, "label": "Row 40" }),
            json!({ "id": 41, "label": "Row 41" }),
            json!({ "id": 42, "label": "Row 42" }),
            json!({ "id": 43, "label": "Row 43" }),
            json!({ "id": 44, "label": "Row 44" }),
            json!({ "id": 45, "label": "Row 45" }),
            json!({ "id": 46, "label": "Row 46" }),
            json!({ "id": 47, "label": "Row 47" }),
            json!({ "id": 48, "label": "Row 48" }),
            json!({ "id": 49, "label": "Row 49" }),
        ])
    });
    &ROWS
}

pub fn order() -> &'static Value {
    static ORDER: LazyLock<Value> = LazyLock::new(|| json!({ "a": 2, "b": 1 }));
    &ORDER
}
