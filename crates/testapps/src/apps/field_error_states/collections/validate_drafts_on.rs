use cargohold::{
    Collection, CollectionVersions, Drafts, Field, FieldAdmin, ValidateArgs, Validity, checkbox,
    js::{Js, Prop},
    text,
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

fn validated_field_validate(args: ValidateArgs) -> Validity {
    if args.data.prop("failValidation").is_truthy() {
        return Validity::from(
            "Validation failed: simulated validation error to test save button \
        behavior.",
        );
    }
    Validity::Valid
}
