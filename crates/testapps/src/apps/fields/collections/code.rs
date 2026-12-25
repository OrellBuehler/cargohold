use cargohold::{Collection, FieldAdmin, code, document};

pub fn code_fields() -> Collection {
    Collection::new("code-fields")
        .field(code("javascript").admin(FieldAdmin::new().language("javascript")))
        .field(code("typescript").admin(FieldAdmin::new().language("typescript")))
        .field(code("json").admin(FieldAdmin::new().language("json")))
        .field(code("html").admin(FieldAdmin::new().language("html")))
        .field(code("css").admin(FieldAdmin::new().language("css")))
        .field(code("codeWithPadding").admin(
            FieldAdmin::new().editor_options(document! { "padding": { "bottom": 25, "top": 25 } }),
        ))
        .versions(false)
}
