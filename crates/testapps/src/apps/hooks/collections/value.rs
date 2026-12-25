use cargohold::{Collection, FieldHookArgs, FieldHookOutput, Value, text};

pub fn value_collection() -> Collection {
    Collection::new("value-hooks")
        .field(
            text("slug")
                .before_validate(slug_before_validate)
                .before_change(slug_before_change),
        )
        .field(text("beforeValidate_value"))
        .field(text("beforeChange_value"))
        .versions(false)
}

fn slug_before_validate(args: FieldHookArgs) -> FieldHookOutput {
    with_text(args.value, "beforeValidate_value")
}

fn with_text(value: Option<Value>, name: &str) -> FieldHookOutput {
    let text = match &value {
        None => "undefined".into(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    };
    FieldHookOutput {
        value,
        ..FieldHookOutput::default()
    }
    .set_sibling(name, text)
}

fn slug_before_change(args: FieldHookArgs) -> FieldHookOutput {
    with_text(args.value, "beforeChange_value")
}
