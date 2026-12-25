use cargohold::{
    Collection, CollectionVersions, Drafts, Error, Field, FieldAdmin, Result, ValidateArgs,
    Validity, checkbox, text,
};

pub fn validate_drafts_on() -> Collection {
    Collection::new("validate-drafts-on")
        .fields(validate_drafts_on_fields())
        .versions(CollectionVersions::new().drafts(Drafts::new().validate(true)))
}

pub fn validate_drafts_on_fields() -> Vec<Field> {
    vec![
        text("title").required().into(),
        checkbox("failValidation")
            .admin(FieldAdmin::new().description(
                "Check this box to simulate a validation failure. The save button \
        should remain enabled after the failure.",
            ))
            .default_value(false)
            .into(),
        text("validatedField")
            .admin(FieldAdmin::new().description(
                "This field will fail validation if \"Fail Validation\" checkbox \
        is checked. This simulates validation failures from business \
        logic, network errors, or third-party validation.",
            ))
            .validate(validated_field_validate)
            .into(),
    ]
}

// Not ported yet: field-error-states/collections/ValidateDraftsOn/index.ts:29
//
// (value, { data }) => {
//   if ((data as any)?.failValidation) {
//     return 'Validation failed: simulated validation error to test save button behavior.'
//   }
//   return true
// }
fn validated_field_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "field-error-states/collections/ValidateDraftsOn/index.ts:29",
    ))
}
