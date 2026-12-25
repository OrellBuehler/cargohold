use cargohold::{
    Block, Collection, FieldAdmin, FieldComponents, Label, SelectOption, array, blocks,
    collapsible, group, radio, relationship, text, ui,
};

pub fn custom_fields() -> Collection {
    Collection::new("custom-fields")
        .field(
            text("customTextServerField")
                .max_length(100)
                .admin(
                    FieldAdmin::new()
                        .placeholder("This is a placeholder")
                        .components(FieldComponents {
                            after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                            before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                            label: Some("/collections/CustomFields/fields/Text/LabelServer.js#CustomServerLabel".into()),
                            description: Some("/collections/CustomFields/fields/Text/DescriptionServer.js#CustomServerDescription".into()),
                            error: Some("/collections/CustomFields/CustomError.js#CustomError".into()),
                            ..FieldComponents::default()
                        }),
                )
                .min_length(3),
        )
        .field(text("fieldWithUndefinedComponents"))
        .field(
            text("customTextClientField")
                .max_length(100)
                .admin(
                    FieldAdmin::new()
                        .placeholder("This is a placeholder")
                        .components(FieldComponents {
                            after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                            before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                            label: Some("/collections/CustomFields/fields/Text/LabelClient.js#CustomClientLabel".into()),
                            field: Some("/collections/CustomFields/fields/Text/FieldClient.js#CustomClientField".into()),
                            description: Some("/collections/CustomFields/fields/Text/DescriptionClient.js#CustomClientDescription".into()),
                            error: Some("/collections/CustomFields/CustomError.js#CustomError".into()),
                            ..FieldComponents::default()
                        }),
                )
                .min_length(3),
        )
        .field(text("descriptionAsString").admin(FieldAdmin::new().description("Static field description.")))
        .field(text("descriptionAsFunction").admin(FieldAdmin::new().description(Label::new(|_| "Function description".to_string()))))
        .field(
            text("descriptionAsComponent").admin(FieldAdmin::new().components(FieldComponents {
                description: Some("/collections/CustomFields/FieldDescription/index.js#FieldDescriptionComponent".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            text("customSelectField").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/CustomFields/fields/Select/index.js#CustomSelect".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            text("customSelectInput").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/CustomFields/fields/Select/CustomInput.js#CustomInput".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            text("customMultiSelectField")
                .has_many(true)
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some("/collections/CustomFields/fields/Select/CustomMultiSelect.js#CustomMultiSelect".into()),
                    ..FieldComponents::default()
                })),
        )
        .field(
            relationship("relationshipFieldWithBeforeAfterInputs", "posts").admin(FieldAdmin::new().components(FieldComponents {
                after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                ..FieldComponents::default()
            })),
        )
        .field(
            array("arrayFieldWithBeforeAfterInputs")
                .admin(FieldAdmin::new().components(FieldComponents {
                    after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                    before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                    ..FieldComponents::default()
                }))
                .field(text("someTextField")),
        )
        .field(
            blocks("blocksFieldWithBeforeAfterInputs")
                .admin(FieldAdmin::new().components(FieldComponents {
                    after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                    before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                    ..FieldComponents::default()
                }))
                .block(block_fields()),
        )
        .field(
            collapsible("Collapsible Field With Before & After Inputs")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                            before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                            ..FieldComponents::default()
                        })
                        .description("This is a collapsible field.")
                        .init_collapsed(false),
                )
                .field(text("text")),
        )
        .field(
            group("groupFieldWithBeforeAfterInputs")
                .admin(FieldAdmin::new().components(FieldComponents {
                    after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                    before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                    ..FieldComponents::default()
                }))
                .field(text("textOne"))
                .field(text("textTwo")),
        )
        .field(
            radio(
                "radioFieldWithBeforeAfterInputs",
                [
                    SelectOption::from((
                        "one",
                        Label::languages([("en", "Value One"), ("es", "Value Uno")]),
                    )),
                    SelectOption::from(("two", "Value Two")),
                    SelectOption::from(("three", "Value Three")),
                ],
            )
            .label(Label::languages([("en", "Radio en"), ("es", "Radio es")]))
            .admin(FieldAdmin::new().components(FieldComponents {
                after_input: vec!["/collections/CustomFields/AfterInput.js#AfterInput".into()],
                before_input: vec!["/collections/CustomFields/BeforeInput.js#BeforeInput".into()],
                ..FieldComponents::default()
            })),
        )
        .field(
            ui("allButtons").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/CustomFields/fields/Buttons/index.js#AllButtons".into()),
                ..FieldComponents::default()
            })),
        )
        .versions(false)
}

fn block_fields() -> Block {
    Block::new("blockFields").field(text("textField"))
}
