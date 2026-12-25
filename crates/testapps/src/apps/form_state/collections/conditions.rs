use cargohold::{
    Collection, ConditionArgs, FieldAdmin, FieldComponents, checkbox, collapsible,
    js::{Js, Prop},
    row, text,
};

pub fn conditions_collection() -> Collection {
    Collection::new("conditions")
        .field(checkbox("showField"))
        .field(
            text("conditionalCustomField").admin(
                FieldAdmin::new()
                    .condition(|args: ConditionArgs| args.data.prop("showField").is(true))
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
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.data.prop("showField").is(true)),
                )
                .field(text("conditionalRowField")),
        )
        .field(
            collapsible("Conditional Collapsible")
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.data.prop("showField").is(true)),
                )
                .field(text("conditionalCollapsibleField")),
        )
        .field(text("clientValidatedValue"))
        .versions(false)
}
