use cargohold::{Collection, FieldHookArgs, FieldHookOutput, js::Js, text};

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
    let mut output = FieldHookOutput::default();
    output = output.set_sibling("beforeValidate_value", args.value.to_text());
    FieldHookOutput {
        value: args.value,
        ..output
    }
}

fn slug_before_change(args: FieldHookArgs) -> FieldHookOutput {
    let mut output = FieldHookOutput::default();
    output = output.set_sibling("beforeChange_value", args.value.to_text());
    FieldHookOutput {
        value: args.value,
        ..output
    }
}
