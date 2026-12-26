use std::sync::LazyLock;

use cargohold::{
    FieldHookArgs, FieldOperation, Value,
    js::{Js, Prop, pattern},
    json,
};

fn replacements() -> &'static Value {
    static REPLACEMENTS: LazyLock<Value> =
        LazyLock::new(|| json!({ "ä": "ae", "ö": "oe", "ü": "ue", "ß": "ss" }));
    &REPLACEMENTS
}

pub fn slug_before_validate(args: FieldHookArgs) -> Option<Value> {
    if args.value.type_of() == "string" && args.value.length().to_number() > 0.0 {
        return args
            .value
            .lower_case()
            .replaced_with(pattern!("[äöüß]", "g"), |found| {
                replacements().prop(&found.group(0).to_text()).to_text()
            })
            .normalized("NFD")
            .replaced(pattern!(r"[\u0300-\u036f]", "g"), "")
            .replaced(pattern!("[^a-z0-9]+", "g"), "-")
            .replaced(pattern!("^-+|-+$", "g"), "")
            .to_json();
    }
    if args.operation == Some(FieldOperation::Create) || !args.original_doc.prop("slug").is_truthy()
    {
        let fallback_data = args
            .data
            .prop("title")
            .truthy_or(args.original_doc.prop("title"));
        if fallback_data.is_truthy() && fallback_data.type_of() == "string" {
            return fallback_data
                .lower_case()
                .replaced_with(pattern!("[äöüß]", "g"), |found| {
                    replacements().prop(&found.group(0).to_text()).to_text()
                })
                .normalized("NFD")
                .replaced(pattern!(r"[\u0300-\u036f]", "g"), "")
                .replaced(pattern!("[^a-z0-9]+", "g"), "-")
                .replaced(pattern!("^-+|-+$", "g"), "")
                .to_json();
        }
    }
    args.value
}
