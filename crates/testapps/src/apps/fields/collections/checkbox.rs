use cargohold::{Collection, ValidateArgs, Validity, checkbox};

pub fn checkbox_fields() -> Collection {
    Collection::new("checkbox-fields")
        .field(checkbox("checkbox").required())
        .field(checkbox("checkboxNotRequired"))
        .field(
            checkbox("checkboxRequiresTrue")
                .default_value(true)
                .validate(checkbox_requires_true_validate),
        )
        .versions(false)
}

fn checkbox_requires_true_validate(args: ValidateArgs) -> Validity {
    match args.value {
        Some(value) if value == true => Validity::Valid,
        _ => "This field is required.".into(),
    }
}
