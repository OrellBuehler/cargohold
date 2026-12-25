use cargohold::{
    Collection, CollectionAdmin, Component, ComponentConfig, FieldAdmin, FieldComponents, I18n,
    Label, Labels, array, document, group, json, row, text, ui,
};

// Not ported yet: ui_field: a function in data, lexical/collections/Array/index.ts:37
pub fn array_fields() -> Collection {
    Collection::new("array-fields")
        .admin(CollectionAdmin::new().enable_rich_text_link(false))
        .field(text("title"))
        .field(
            array("items")
                .default_value(json!([{ "text": "row one" }, { "text": "row two" }]))
                .field(text("text").required())
                .field(text("anotherText"))
                .field(
                    ui("uiField").admin(FieldAdmin::new().components(FieldComponents {
                        field: Some(Component::from(ComponentConfig {
                            path: "./collections/Array/LabelComponent.js#ArrayRowLabel".into(),
                            server_props: Some(document! { "someFn": { "$function": true } }),
                            ..ComponentConfig::default()
                        })),
                        ..FieldComponents::default()
                    })),
                )
                .field(text("localizedText").localized())
                .field(
                    array("subArray")
                        .field(text("text"))
                        .field(
                            text("textTwo")
                                .label("Second text field")
                                .required()
                                .default_value("default"),
                        )
                        .field(row().field(text("textInRow").required().default_value("default"))),
                )
                .required(),
        )
        .field(
            array("collapsedArray")
                .admin(FieldAdmin::new().init_collapsed(true))
                .field(text("text").required()),
        )
        .field(
            array("localized")
                .default_value(json!([{ "text": "row one" }, { "text": "row two" }]))
                .field(text("text").required())
                .localized()
                .required(),
        )
        .field(
            array("readOnly")
                .admin(FieldAdmin::new().read_only(true))
                .default_value(json!([{ "text": "defaultValue" }, { "text": "defaultValue2" }]))
                .field(text("text")),
        )
        .field(
            array("potentiallyEmptyArray")
                .field(text("text"))
                .field(group("groupInRow").field(text("textInGroupInRow"))),
        )
        .field(
            array("rowLabelAsComponent")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            row_label: Some(
                                "/collections/Array/LabelComponent.js#ArrayRowLabel".into(),
                            ),
                            ..FieldComponents::default()
                        })
                        .description("Row labels rendered as react components."),
                )
                .field(text("title")),
        )
        .field(array("arrayWithMinRows").field(text("text")).min_rows(2))
        .field(
            array("disableSort")
                .default_value(json!([{ "text": "row one" }, { "text": "row two" }]))
                .admin(FieldAdmin::new().is_sortable(false))
                .field(text("text").required()),
        )
        .field(array("nestedArrayLocalized").field(array("array").field(text("text").localized())))
        .field(
            array("externallyUpdatedArray").field(ui("customTextField").admin(
                FieldAdmin::new().components(FieldComponents {
                    field: Some("/collections/Array/CustomTextField.js#CustomTextField".into()),
                    ..FieldComponents::default()
                }),
            )),
        )
        .field(
            array("customArrayField")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some("/collections/Array/CustomArrayField.js#CustomArrayField".into()),
                    ..FieldComponents::default()
                }))
                .field(text("text")),
        )
        .field(
            ui("ui").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/Array/AddRowButton.js".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            array("arrayWithLabels")
                .labels(Labels::new(
                    Label::new(array_with_labels_singular),
                    Label::new(array_with_labels_plural),
                ))
                .field(text("text")),
        )
}

// Not ported yet: lexical/collections/Array/index.ts:253
//
// ({ t }) => t('authentication:account')
fn array_with_labels_singular(_: I18n) -> String {
    String::new()
}

// Not ported yet: lexical/collections/Array/index.ts:254
//
// ({ t }) => t('authentication:generate')
fn array_with_labels_plural(_: I18n) -> String {
    String::new()
}
