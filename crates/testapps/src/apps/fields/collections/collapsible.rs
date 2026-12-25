use cargohold::{
    Collection, Component, FieldAdmin, FieldComponents, array, collapsible, document, group, text,
    unlabeled_collapsible,
};

pub fn collapsible_fields() -> Collection {
    Collection::new("collapsible-fields")
        .field(
            collapsible("Collapsible Field")
                .admin(
                    FieldAdmin::new()
                        .description("This is a collapsible field.")
                        .init_collapsed(false),
                )
                .field(text("text").required())
                .field(
                    group("group").field(text("textWithinGroup")).field(
                        group("subGroup").field(text("textWithinSubGroup")).field(
                            text("requiredTextWithinSubGroup")
                                .required()
                                .default_value("required text"),
                        ),
                    ),
                ),
        )
        .field(
            collapsible("Collapsible Field - Collapsed by Default")
                .admin(
                    FieldAdmin::new()
                        .description("This is a collapsible field.")
                        .init_collapsed(true),
                )
                .field(text("someText"))
                .field(
                    group("group2")
                        .field(text("textWithinGroup"))
                        .field(group("subGroup").field(text("textWithinSubGroup"))),
                ),
        )
        .field(
            unlabeled_collapsible()
                .admin(
                    FieldAdmin::new()
                        .description("Collapsible label rendered from a function.")
                        .init_collapsed(true)
                        .components(FieldComponents {
                            label: Some(Component::with_props(
                                "/collections/Collapsible/CustomLabel/index.js#CustomLabelComponent",
                                document! {
                                    "fallback": "Custom Collapsible Label",
                                    "path": "functionTitleField",
                                    "style": {},
                                },
                            )),
                            ..FieldComponents::default()
                        }),
                )
                .field(text("functionTitleField")),
        )
        .field(
            unlabeled_collapsible()
                .admin(
                    FieldAdmin::new()
                        .description("Collapsible label rendered as a react component.")
                        .components(FieldComponents {
                            label: Some(Component::with_props(
                                "/collections/Collapsible/CustomLabel/index.js#CustomLabelComponent",
                                document! { "path": "componentTitleField", "style": {} },
                            )),
                            ..FieldComponents::default()
                        }),
                )
                .field(text("componentTitleField"))
                .field(
                    unlabeled_collapsible()
                        .admin(FieldAdmin::new().components(FieldComponents {
                            label: Some(Component::with_props(
                                "/collections/Collapsible/CustomLabel/index.js#CustomLabelComponent",
                                document! { "fallback": "Nested Collapsible", "path": "nestedTitle", "style": {} },
                            )),
                            ..FieldComponents::default()
                        }))
                        .field(text("nestedTitle")),
                ),
        )
        .field(
            array("arrayWithCollapsibles").field(
                unlabeled_collapsible()
                    .admin(FieldAdmin::new().components(FieldComponents {
                        label: Some("/collections/Collapsible/NestedCustomLabel/index.js#NestedCustomLabel".into()),
                        ..FieldComponents::default()
                    }))
                    .field(text("innerCollapsible")),
            ),
        )
}
