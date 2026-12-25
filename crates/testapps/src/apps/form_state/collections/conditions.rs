use cargohold::{
    Collection, ConditionArgs, FieldAdmin, FieldComponents, checkbox, collapsible, row, text,
};

pub fn conditions_collection() -> Collection {
    Collection::new("conditions")
        .field(checkbox("showField"))
        .field(
            text("conditionalCustomField").admin(
                FieldAdmin::new()
                    .condition(conditional_custom_field_condition)
                    .components(FieldComponents {
                        field: Some(
                            "./collections/Conditions/CustomField.js#CustomTextField".into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(
            row()
                .admin(FieldAdmin::new().condition(row_condition))
                .field(text("conditionalRowField")),
        )
        .field(
            collapsible("Conditional Collapsible")
                .admin(FieldAdmin::new().condition(conditional_collapsible_condition))
                .field(text("conditionalCollapsibleField")),
        )
        .field(text("clientValidatedValue"))
        .versions(false)
}

// Not ported yet: form-state/collections/Conditions/index.ts:16
//
// (data) => data?.showField === true
fn conditional_custom_field_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: form-state/collections/Conditions/index.ts:25
//
// (data) => data?.showField === true
fn row_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: form-state/collections/Conditions/index.ts:38
//
// (data) => data?.showField === true
fn conditional_collapsible_condition(_: ConditionArgs) -> bool {
    true
}
