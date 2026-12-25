use cargohold::{
    Block, Collection, CollectionAdmin, ConditionArgs, FieldAdmin, FieldComponents, array, blocks,
    checkbox, group, number, radio, rich_text, row, select, tabs, text, unnamed_tab,
};

pub fn conditional_logic() -> Collection {
    Collection::new("conditional-logic")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").required())
        .field(checkbox("toggleField"))
        .field(
            text("fieldWithDocIDCondition")
                .admin(FieldAdmin::new().condition(field_with_doc_id_condition_condition)),
        )
        .field(
            text("fieldWithCondition")
                .admin(FieldAdmin::new().condition(field_with_condition_condition)),
        )
        .field(
            row()
                .admin(FieldAdmin::new().condition(row_condition))
                .field(text("rowFieldWithCondition")),
        )
        .field(
            text("fieldWithOperationCondition")
                .admin(FieldAdmin::new().condition(field_with_operation_condition_condition)),
        )
        .field(
            text("customFieldWithField").admin(
                FieldAdmin::new()
                    .components(FieldComponents {
                        field: Some("/collections/ConditionalLogic/CustomFieldWithField.js".into()),
                        ..FieldComponents::default()
                    })
                    .condition(custom_field_with_field_condition),
            ),
        )
        .field(
            text("customFieldWithHOC")
                .label("Custom Field With HOC (legacy)")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            field: Some(
                                "/collections/ConditionalLogic/CustomFieldWithHOC.js".into(),
                            ),
                            ..FieldComponents::default()
                        })
                        .condition(custom_field_with_hoc_condition),
                ),
        )
        .field(
            text("customClientFieldWithCondition").admin(
                FieldAdmin::new()
                    .components(FieldComponents {
                        field: Some("/collections/ConditionalLogic/CustomClientField.js".into()),
                        ..FieldComponents::default()
                    })
                    .condition(custom_client_field_with_condition_condition),
            ),
        )
        .field(
            text("customServerFieldWithCondition").admin(
                FieldAdmin::new()
                    .components(FieldComponents {
                        field: Some("/collections/ConditionalLogic/CustomServerField.js".into()),
                        ..FieldComponents::default()
                    })
                    .condition(custom_server_field_with_condition_condition),
            ),
        )
        .field(
            rich_text("conditionalRichText")
                .admin(FieldAdmin::new().condition(conditional_rich_text_condition)),
        )
        .field(
            text("userConditional").admin(FieldAdmin::new().condition(user_conditional_condition)),
        )
        .field(
            group("parentGroup")
                .field(checkbox("enableParentGroupFields").default_value(false))
                .field(
                    text("siblingField").admin(
                        FieldAdmin::new()
                            .description("Ensures we can rely on nested fields within `data`.")
                            .condition(sibling_field_condition),
                    ),
                ),
        )
        .field(
            text("reliesOnParentGroup").admin(
                FieldAdmin::new()
                    .description("Ensures we can rely on nested fields within `siblingsData`.")
                    .condition(relies_on_parent_group_condition),
            ),
        )
        .field(select("groupSelection", ["group1", "group2"]))
        .field(
            group("group1")
                .field(text("group1Field"))
                .admin(FieldAdmin::new().condition(group1_condition)),
        )
        .field(
            group("group2")
                .field(text("group2Field"))
                .admin(FieldAdmin::new().condition(group2_condition)),
        )
        .field(checkbox("enableConditionalFields"))
        .field(
            array("arrayWithConditionalField")
                .field(text("text"))
                .field(
                    text("textWithCondition")
                        .admin(FieldAdmin::new().condition(text_with_condition_condition)),
                ),
        )
        .field(blocks("blocksWithConditionalField").block(block_with_conditional_field()))
        .field(blocks("blocksWithRadioCondition").block(block_with_radio_condition()))
        .field(checkbox("enableTabs"))
        .field(
            tabs()
                .admin(FieldAdmin::new().condition(tabs_condition))
                .tab(
                    unnamed_tab("Tab With Condition 1")
                        .description("Description for conditional tab 1")
                        .field(text("conditionalTabsField1")),
                )
                .tab(
                    unnamed_tab("Tab With Condition 2")
                        .description("Description for conditional tab 2")
                        .field(text("conditionalTabsField2")),
                ),
        )
        .field(
            array("arrayOne").field(text("title")).field(
                array("arrayTwo")
                    .field(
                        select(
                            "selectOptions",
                            [("optionOne", "Option One"), ("optionTwo", "Option Two")],
                        )
                        .default_value("optionOne"),
                    )
                    .field(
                        array("arrayThree").field(
                            number("numberField")
                                .admin(FieldAdmin::new().condition(number_field_condition)),
                        ),
                    ),
            ),
        )
        .versions(false)
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:24
//
// ({ id }) => !id
fn field_with_doc_id_condition_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:31
//
// ({ toggleField }) => Boolean(toggleField)
fn field_with_condition_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:37
//
// ({ toggleField }) => Boolean(toggleField)
fn row_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:50
//
// (data, siblingData, { operation }) => {
//   if (operation === 'create') {
//     return true
//   }
//
//   return false
// }
fn field_with_operation_condition_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:66
//
// ({ toggleField }) => Boolean(toggleField)
fn custom_field_with_field_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:77
//
// ({ toggleField }) => Boolean(toggleField)
fn custom_field_with_hoc_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:87
//
// ({ toggleField }) => Boolean(toggleField)
fn custom_client_field_with_condition_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:97
//
// ({ toggleField }) => Boolean(toggleField)
fn custom_server_field_with_condition_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:104
//
// ({ toggleField }) => Boolean(toggleField)
fn conditional_rich_text_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:111
//
// (_data, _siblingData, { user }) => {
//   return Boolean(user?.canViewConditionalField)
// }
fn user_conditional_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:130
//
// ({ parentGroup }) => Boolean(parentGroup?.enableParentGroupFields)
fn sibling_field_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:140
//
// (_, { parentGroup }) => Boolean(parentGroup?.enableParentGroupFields)
fn relies_on_parent_group_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:158
//
// ({ groupSelection }) => groupSelection === 'group1'
fn group1_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:171
//
// ({ groupSelection }) => groupSelection === 'group2'
fn group2_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:190
//
// (data) => data.enableConditionalFields
fn text_with_condition_condition(_: ConditionArgs) -> bool {
    true
}

fn block_with_conditional_field() -> Block {
    Block::new("blockWithConditionalField")
        .field(text("text"))
        .field(text("textWithCondition").admin(
            FieldAdmin::new().condition(block_with_conditional_field_text_with_condition_condition),
        ))
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:210
//
// (data) => data.enableConditionalFields
fn block_with_conditional_field_text_with_condition_condition(_: ConditionArgs) -> bool {
    true
}

fn block_with_radio_condition() -> Block {
    Block::new("blockWithRadioCondition")
        .db_name("bRadioCon")
        .field(
            radio("radioTrigger", [("show", "Show"), ("hide", "Hide")])
                .db_name("rTrig")
                .default_value("hide"),
        )
        .field(
            text("conditionalTextField")
                .admin(FieldAdmin::new().condition(conditional_text_field_condition)),
        )
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:239
//
// (_data, siblingData) => siblingData?.radioTrigger === 'show'
fn conditional_text_field_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:253
//
// ({ enableTabs }) => Boolean(enableTabs)
fn tabs_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: fields/collections/ConditionalLogic/index.ts:313
//
// (data, siblingData, { path }) => {
//   // Ensure path has enough depth
//   if (path.length < 5) {
//     return false
//   }
//
//   const arrayOneIndex = parseInt(String(path[1]), 10)
//   const arrayTwoIndex = parseInt(String(path[3]), 10)
//
//   const arrayOneItem = data.arrayOne?.[arrayOneIndex]
//   const arrayTwoItem = arrayOneItem?.arrayTwo?.[arrayTwoIndex]
//
//   return arrayTwoItem?.selectOptions === 'optionTwo'
// }
fn number_field_condition(_: ConditionArgs) -> bool {
    true
}
