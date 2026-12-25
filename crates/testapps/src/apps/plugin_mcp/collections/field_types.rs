use cargohold::{
    Collection, ConditionArgs, FieldAdmin, FieldComponents, array, checkbox, code, collapsible,
    date, email, group, json, number, radio, row, select, tab, tabs, text, textarea, ui,
    unnamed_tab, upload,
};

pub fn field_types() -> Collection {
    Collection::new("field-types")
        .field(text("textField").admin(FieldAdmin::new().description("A simple text field")))
        .field(textarea("textareaField").admin(FieldAdmin::new().description("A textarea field")))
        .field(number("numberField").admin(FieldAdmin::new().description("A number field")))
        .field(email("emailField").admin(FieldAdmin::new().description("An email field")))
        .field(checkbox("checkboxField").admin(FieldAdmin::new().description("A checkbox field")))
        .field(date("dateField").admin(FieldAdmin::new().description("A date field")))
        .field(code("codeField").admin(FieldAdmin::new().description("A code field")))
        .field(json("jsonField").admin(FieldAdmin::new().description("A JSON field")))
        .field(
            select(
                "selectField",
                [
                    ("option1", "Option One"),
                    ("option2", "Option Two"),
                    ("option3", "Option Three"),
                ],
            )
            .admin(FieldAdmin::new().description("A select field")),
        )
        .field(
            radio(
                "radioField",
                [
                    ("radio1", "Radio One"),
                    ("radio2", "Radio Two"),
                    ("radio3", "Radio Three"),
                ],
            )
            .admin(FieldAdmin::new().description("A radio field")),
        )
        .field(
            array("arrayField")
                .admin(FieldAdmin::new().description("An array field with nested items"))
                .field(text("item"))
                .field(number("itemNumber")),
        )
        .field(
            group("groupField")
                .admin(
                    FieldAdmin::new()
                        .condition(group_field_condition)
                        .description("A group field with nested properties"),
                )
                .field(text("groupText").required())
                .field(number("groupNumber").required()),
        )
        .field(
            upload("uploadField", "media").admin(FieldAdmin::new().description("An upload field")),
        )
        .field(ui("uiField").admin(FieldAdmin::new().components(FieldComponents::default())))
        .field(
            collapsible("Collapsible Section").field(
                text("collapsibleText").admin(
                    FieldAdmin::new().description("Text field inside a collapsible container"),
                ),
            ),
        )
        .field(
            row().field(
                text("rowText")
                    .admin(FieldAdmin::new().description("Text field inside a row container")),
            ),
        )
        .field(
            tabs()
                .tab(
                    tab("namedTab").label("Named Tab").field(
                        text("namedTabText")
                            .admin(FieldAdmin::new().description("Text field inside a named tab")),
                    ),
                )
                .tab(
                    unnamed_tab("Unnamed Tab").field(
                        text("unnamedTabText").admin(
                            FieldAdmin::new().description("Text field inside an unnamed tab"),
                        ),
                    ),
                ),
        )
        .field(checkbox("requireGroupField"))
        .versions(false)
}

// Not ported yet: plugin-mcp/collections/FieldTypes.ts:114
//
// (_data, siblingData) => siblingData.requireGroupField === true
fn group_field_condition(_: ConditionArgs) -> bool {
    true
}
