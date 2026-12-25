use cargohold::{
    Block, BlockAdmin, Collection, Component, ConditionArgs, Field, FieldAdmin, FieldComponents,
    FieldHookArgs, Label, Labels, Position, Value, array, blocks, checkbox, collapsible, document,
    group, json, number, rich_text, row, tab, tabs, text, textarea, ui, unnamed_tab,
};

// Not ported yet: rich_text: editor (lexicalEditor), fields/collections/Blocks/index.ts:30
fn content() -> Block {
    Block::new("content")
        .image_url("/api/uploads/file/payload480x320.jpg")
        .interface_name("ContentBlock")
        .admin(BlockAdmin::new().components([(
            "Label".to_string(),
            Component::from("./collections/Blocks/components/CustomBlockLabel.tsx"),
        )]))
        .field(text("text").required())
        .field(rich_text("richText"))
}

fn with_icon() -> Block {
    Block::new("withIcon")
        .interface_name("WithIconBlock")
        .admin(BlockAdmin::new().images(document! {
            "icon": { "url": "/api/uploads/file/payload20x20.png", "alt": "Block icon" },
            "thumbnail": {
                "url": "/api/uploads/file/payload480x320.jpg",
                "alt": "Block thumbnail",
            },
        }))
        .field(text("title").required())
}

fn no_blockname() -> Block {
    Block::new("noBlockname")
        .interface_name("NoBlockname")
        .admin(BlockAdmin::new().disable_block_name(true))
        .field(text("text"))
}

fn number_block() -> Block {
    Block::new("number")
        .interface_name("NumberBlock")
        .field(number("number").required())
}

fn text_required() -> Block {
    Block::new("textRequired").field(text("text").required())
}

fn sub_blocks() -> Block {
    Block::new("subBlocks")
        .interface_name("SubBlocksBlock")
        .field(
            collapsible("Collapsible within Block").field(
                blocks("subBlocks")
                    .block(text_required())
                    .block(number_block()),
            ),
        )
}

fn tabs_block() -> Block {
    Block::new("tabs").interface_name("TabsBlock").field(
        tabs().tab(
            unnamed_tab("Tab with Collapsible")
                .field(collapsible("Collapsible within Block").field(text("textInCollapsible")))
                .field(row().field(text("textInRow"))),
        ),
    )
}

fn blocks_field() -> Field {
    blocks("blocks")
        .block(content())
        .block(with_icon())
        .block(no_blockname())
        .block(number_block())
        .block(sub_blocks())
        .block(tabs_block())
        .default_value(json!([
            {
                "blockName": "First block",
                "blockType": "content",
                "text": "first block",
                "richText": {
                    "root": {
                        "type": "root",
                        "children": [
                            {
                                "type": "paragraph",
                                "children": [],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "textFormat": 0,
                                "textStyle": "",
                                "version": 1,
                            },
                        ],
                        "direction": null,
                        "format": "",
                        "indent": 0,
                        "version": 1,
                    },
                },
            },
            {
                "blockName": "Second block",
                "blockType": "number",
                "number": 342,
            },
            {
                "blockName": "Sub-block demonstration",
                "blockType": "subBlocks",
                "subBlocks": [
                    {
                        "blockName": "First sub block",
                        "blockType": "number",
                        "number": 123,
                    },
                    {
                        "blockName": "Second sub block",
                        "blockType": "textRequired",
                        "text": "second sub block",
                    },
                ],
            },
            { "blockType": "noBlockname", "text": "Hello world" },
        ]))
        .required()
        .into()
}

fn tabs_field() -> Field {
    tabs()
        .tab(
            tab("conditionalTab")
                .label("Conditional Tab")
                .description("This tab should only be visible when the conditional field is checked.")
                .field(
                    text("conditionalTabField")
                        .label("Conditional Tab Field")
                        .default_value("This field should only be visible when the conditional tab is visible."),
                )
                .field(
                    checkbox("nestedConditionalTabVisible")
                        .label("Toggle Nested Conditional Tab")
                        .default_value(true)
                        .admin(FieldAdmin::new().description(
                            "When active, the nested conditional tab should be visible. When \
        inactive, it should be hidden.",
                        )),
                )
                .field(
                    group("conditionalTabGroup")
                        .field(text("conditionalTabGroupTitle"))
                        .field(
                            tabs().tab(
                                tab("conditionalTab")
                                    .label("Duplicate conditional tab")
                                    .admin(FieldAdmin::new().condition(conditional_tab_condition)),
                            ),
                        ),
                )
                .field(
                    tabs()
                        .tab(
                            unnamed_tab("Nested Unconditional Tab")
                                .description("Description for a nested unconditional tab")
                                .field(text("nestedUnconditionalTabInput")),
                        )
                        .tab(
                            unnamed_tab("Nested Conditional Tab")
                                .description("Here is a description for a nested conditional tab")
                                .field(textarea("nestedConditionalTabInput").default_value(
                                    "This field should only be visible when the nested conditional \
        tab is visible.",
                                ))
                                .admin(FieldAdmin::new().condition(nested_conditional_tab_condition)),
                        ),
                )
                .admin(FieldAdmin::new().condition(tabs_fields_conditional_tab_condition)),
        )
        .tab(
            unnamed_tab("Tab with Array")
                .description("This tab has an array.")
                .field(
                    ui("demoUIField")
                        .label("Demo UI Field")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some("/collections/Tabs/UIField.js#UIField".into()),
                            ..FieldComponents::default()
                        })),
                )
                .field(
                    array("array")
                        .labels(Labels::new("Item", "Items"))
                        .required()
                        .field(text("text").required()),
                ),
        )
        .tab(
            unnamed_tab("Tab with Blocks")
                .description("Blocks are rendered here to ensure they populate and render correctly.")
                .field(blocks_field()),
        )
        .tab(
            unnamed_tab("Tab with Group")
                .description("This tab has a group, which should not render its top border or margin.")
                .field(
                    group("group")
                        .label("Group")
                        .field(number("number").required()),
                ),
        )
        .tab(
            unnamed_tab("Tab with Row")
                .description("This tab has a row field.")
                .field(
                    row()
                        .field(
                            text("textInRow")
                                .required()
                                .admin(FieldAdmin::new().width("50%")),
                        )
                        .field(
                            number("numberInRow")
                                .required()
                                .admin(FieldAdmin::new().width("50%")),
                        ),
                )
                .field(json("json")),
        )
        .tab(
            tab("tab")
                .label("Tab with Name")
                .interface_name("TabWithName")
                .description("This tab has a name, which should namespace the contained fields.")
                .field(
                    array("array")
                        .labels(Labels::new("Item", "Items"))
                        .required()
                        .field(text("text").required()),
                )
                .field(text("text"))
                .field(text("defaultValue").default_value("default text inside of a named tab"))
                .field(row().field(array("arrayInRow").field(text("textInArrayInRow")))),
        )
        .tab(
            tab("namedTabWithDefaultValue")
                .description("This tab has a name, which should namespace the contained fields.")
                .field(text("defaultValue").default_value("default text inside of a named tab")),
        )
        .tab(
            tab("localizedTab")
                .label(Label::languages([
                    ("en", "Localized Tab en"),
                    ("es", "Localized Tab es"),
                ]))
                .localized()
                .description("This tab is localized and requires a name")
                .field(text("text")),
        )
        .tab(
            tab("accessControlTab")
                .read_access(|_| false)
                .description("This tab is cannot be read")
                .field(text("text")),
        )
        .tab(
            tab("hooksTab")
                .label("Hooks Tab")
                .before_validate(hooks_tab_before_validate)
                .before_change(hooks_tab_before_change)
                .after_change(hooks_tab_after_change)
                .after_read(hooks_tab_after_read)
                .description("This tab has hooks")
                .field(checkbox("beforeValidate"))
                .field(checkbox("beforeChange"))
                .field(checkbox("afterChange"))
                .field(checkbox("afterRead")),
        )
        .tab(
            tab("camelCaseTab").field(
                array("array")
                    .field(text("text").localized())
                    .field(array("array").field(text("text"))),
            ),
        )
        .into()
}

pub fn tabs_fields() -> Collection {
    Collection::new("tabs-fields")
        .read_access(|_| true)
        .field(text("sidebarField").label("Sidebar Field").admin(
            FieldAdmin::new().position(Position::Sidebar).description(
                "This should not collapse despite there being many tabs pushing \
        the main fields open.",
            ),
        ))
        .field(
            checkbox("conditionalTabVisible")
                .label("Toggle Conditional Tab")
                .admin(FieldAdmin::new().position(Position::Sidebar).description(
                    "When active, the conditional tab should be visible. When inactive, \
        it should be hidden.",
                )),
        )
        .field(tabs_field())
        .field(
            collapsible("Tabs within Collapsible").field(
                tabs()
                    .tab(
                        unnamed_tab("Nested Tab One")
                            .description("Here is a description for a nested tab")
                            .field(textarea("textarea")),
                    )
                    .tab(
                        unnamed_tab("Nested Tab Two")
                            .description("Description for tab two")
                            .field(text("anotherText").required()),
                    )
                    .tab(
                        tab("nestedTab")
                            .label("Nested Tab with Name")
                            .description(
                                "This tab has a name, which should namespace the contained fields.",
                            )
                            .field(text("text")),
                    ),
            ),
        )
        .field(
            ui("activeTabButton").admin(
                FieldAdmin::new()
                    .components(FieldComponents {
                        field: Some("/collections/Tabs/ActiveTabButton.js#ActiveTabButton".into()),
                        ..FieldComponents::default()
                    })
                    .position(Position::Sidebar),
            ),
        )
}

fn conditional_tab_condition(args: ConditionArgs) -> bool {
    is_nested_tab_visible(&args)
}

fn nested_conditional_tab_condition(args: ConditionArgs) -> bool {
    is_nested_tab_visible(&args)
}

fn tabs_fields_conditional_tab_condition(args: ConditionArgs) -> bool {
    args.data
        .get("conditionalTabVisible")
        .is_some_and(|shown| shown == true)
}

fn hooks_tab_before_validate(args: FieldHookArgs) -> Value {
    let data = args.data.as_deref();
    let mut tab = data.and_then(|data| data.get("hooksTab")).cloned();
    let tab = tab.get_or_insert_with(|| json!({}));
    tab["beforeValidate"] = true.into();
    tab.take()
}

fn hooks_tab_before_change(args: FieldHookArgs) -> Value {
    let data = args.data.as_deref();
    let mut tab = data.and_then(|data| data.get("hooksTab")).cloned();
    let tab = tab.get_or_insert_with(|| json!({}));
    tab["beforeChange"] = true.into();
    tab.take()
}

fn hooks_tab_after_change(args: FieldHookArgs) -> Option<Value> {
    let mut tab = args.original_doc?.get("hooksTab")?.clone();
    tab["afterChange"] = true.into();
    Some(tab)
}

fn hooks_tab_after_read(args: FieldHookArgs) -> Value {
    let data = args.data.as_deref();
    let mut tab = data.and_then(|data| data.get("hooksTab")).cloned();
    let tab = tab.get_or_insert_with(|| json!({}));
    tab["afterRead"] = true.into();
    tab.take()
}

fn is_nested_tab_visible(args: &ConditionArgs) -> bool {
    let tab = args.data.get("conditionalTab");
    let visible = tab.and_then(|tab| tab.get("nestedConditionalTabVisible"));
    visible.is_some_and(|visible| visible == true)
}
