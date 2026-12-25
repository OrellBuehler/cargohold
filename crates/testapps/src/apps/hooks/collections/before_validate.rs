use cargohold::{Collection, FieldHookArgs, Value, json, select, text};

pub fn before_validate_collection() -> Collection {
    Collection::new("before-validate")
        .field(text("title").before_validate(|_| json!("reset in beforeValidate")))
        .field(
            select("selection", [("a", "A"), ("b", "B")])
                .before_validate(selection_before_validate),
        )
        .versions(false)
}

fn selection_before_validate(args: FieldHookArgs) -> Option<Value> {
    args.req.context.get("beforeValidateTest")?;
    if args.value != Some("a".into()) {
        return Some("beforeValidate value is incorrect".into());
    }
    if args.previous_value != Some("b".into()) {
        return Some("beforeValidate previousValue is incorrect".into());
    }
    args.value
}
