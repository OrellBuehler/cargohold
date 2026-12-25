use cargohold::{Collection, FieldHookArgs, Value, text};

pub fn hooks() -> Collection {
    Collection::new("hooks")
        .update_access(|_| true)
        .field(
            text("cannotMutateRequired")
                .update_access(|_| false)
                .required(),
        )
        .field(
            text("cannotMutateNotRequired")
                .update_access(|_| false)
                .before_change(cannot_mutate_not_required_before_change),
        )
        .field(text("canMutate").update_access(|_| true))
        .versions(false)
}

fn cannot_mutate_not_required_before_change(args: FieldHookArgs) -> Value {
    let value = args.value.filter(|value| !value.is_null() && value != "");
    value.unwrap_or_else(|| "no value found".into())
}
