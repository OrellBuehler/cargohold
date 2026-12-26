use std::sync::LazyLock;

use cargohold::{
    Value,
    js::{Js, Prop, pattern},
    json,
};

pub fn entities() -> &'static Value {
    static ENTITIES: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "\"": "&quot;",
            "&": "&amp;",
            "'": "&apos;",
            "<": "&lt;",
            ">": "&gt;",
        })
    });
    &ENTITIES
}

pub fn tag(name: Option<&Value>, content: Option<&Value>) -> Option<Value> {
    if content.is_truthy() {
        Some(Value::from(format!(
            "<{}>{}</{}>",
            name.to_text(),
            content
                .replaced_with(pattern!(r#"[<>&'"]"#, "g"), |found| entities()
                    .prop(&found.group(0).to_text())
                    .to_text())
                .to_text(),
            name.to_text()
        )))
    } else {
        Some(Value::from(""))
    }
}
