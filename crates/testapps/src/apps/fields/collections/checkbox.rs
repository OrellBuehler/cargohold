use cargohold::{Collection, Error, Result, ValidateArgs, Validity, checkbox};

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

// Not ported yet: fields/collections/Checkbox/index.ts:22
//
// (value) => (value ? true : 'This field is required.')
fn checkbox_requires_true_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "fields/collections/Checkbox/index.ts:22",
    ))
}
