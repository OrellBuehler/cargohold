use cargohold::{
    Collection, CollectionAdmin, Component, ComponentConfig, DisabledIn, FieldAdmin,
    FieldComponents, I18n, Label, Labels, array, document, group, json, rich_text, row, text, ui,
};

// Not ported yet: ui_field: a function in data, fields/collections/Array/index.ts:37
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
                .field(rich_text("richTextField"))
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
                .field(group("group").field(text("text")))
                .field(array("array").field(text("text"))),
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
        .field(
            array("arrayWithCustomID")
                .field(text("id").admin(FieldAdmin::new().disabled(DisabledIn {
                    filter: Some(true),
                    ..DisabledIn::default()
                })))
                .field(text("text")),
        )
        .field(
            ui("getDataByPathTest").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/Array/GetDataByPathTest.js".into()),
                ..FieldComponents::default()
            })),
        )
}

// Not ported yet: fields/collections/Array/index.ts:267
//
// ({ t }) => t('authentication:account')
fn array_with_labels_singular(_: I18n) -> String {
    String::new()
}

// Not ported yet: fields/collections/Array/index.ts:268
//
// ({ t }) => t('authentication:generate')
fn array_with_labels_plural(_: I18n) -> String {
    String::new()
}
