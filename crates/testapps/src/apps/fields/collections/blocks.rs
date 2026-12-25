use cargohold::{
    Block, BlockAdmin, BlocksFilter, Collection, Component, ConditionArgs, Error, Field,
    FieldAdmin, FieldComponents, FieldHookArgs, FieldHookOutput, FilterOptionsArgs, Function,
    GraphqlBlock, I18n, Label, Labels, Result, ValidateArgs, Validity, array, blocks, checkbox,
    collapsible, document, group, json, number, relationship, rich_text, row, tabs, text, ui,
    unnamed_tab,
};

pub fn blocks_field() -> Field {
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

// Not ported yet: rich_text: editor (lexicalEditor), fields/collections/Blocks/index.ts:30
fn localized_content() -> Block {
    Block::new("localizedContent")
        .image_url("/api/uploads/file/payload480x320.jpg")
        .interface_name("localizedContentBlock")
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

fn localized_with_icon() -> Block {
    Block::new("localizedWithIcon")
        .interface_name("localizedWithIconBlock")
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

fn localized_no_blockname() -> Block {
    Block::new("localizedNoBlockname")
        .interface_name("localizedNoBlockname")
        .admin(BlockAdmin::new().disable_block_name(true))
        .field(text("text"))
}

fn number_block() -> Block {
    Block::new("number")
        .interface_name("NumberBlock")
        .field(number("number").required())
}

fn localized_number() -> Block {
    Block::new("localizedNumber")
        .interface_name("localizedNumberBlock")
        .field(number("number").required())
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

fn localized_sub_blocks() -> Block {
    Block::new("localizedSubBlocks")
        .interface_name("localizedSubBlocksBlock")
        .field(
            collapsible("Collapsible within Block").field(
                blocks("subBlocks")
                    .block(text_required())
                    .block(number_block()),
            ),
        )
}

fn text_required() -> Block {
    Block::new("textRequired").field(text("text").required())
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

fn localized_tabs() -> Block {
    Block::new("localizedTabs")
        .interface_name("localizedTabsBlock")
        .field(
            tabs().tab(
                unnamed_tab("Tab with Collapsible")
                    .field(collapsible("Collapsible within Block").field(text("textInCollapsible")))
                    .field(row().field(text("textInRow"))),
            ),
        )
}

pub fn block_fields() -> Collection {
    Collection::new("block-fields")
        .field(blocks_field())
        .field(duplicate())
        .field(collapsed_by_default_blocks())
        .field(disable_sort())
        .field(localized_blocks())
        .field(i18n_blocks())
        .field(blocks_with_localized_array())
        .field(blocks_with_similar_configs())
        .field(blocks_with_similar_group())
        .field(blocks_with_min_rows())
        .field(custom_blocks())
        .field(ui_field())
        .field(relationship_blocks())
        .field(block_with_labels())
        .field(deduplicated_blocks())
        .field(deduplicated_blocks2())
        .field(blocks("sharedBlocks").block(shared_block()))
        .field(configuration())
        .field(show_conditional_fields())
        .field(conditional_group())
        .field(show_inline_blocks())
        .field(test_blocks())
        .field(localized_references_localized_block())
        .field(localized_references())
        .field(grouped_blocks())
        .field(read_only())
        .field(enabled_blocks())
        .field(blocks_with_dynamic_filter_options())
        .field(blocks_with_filter_options())
        .versions(false)
}

pub fn duplicate() -> Field {
    blocks("duplicate")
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

pub fn collapsed_by_default_blocks() -> Field {
    blocks("collapsedByDefaultBlocks")
        .block(localized_content())
        .block(localized_with_icon())
        .block(localized_no_blockname())
        .block(localized_number())
        .block(localized_sub_blocks())
        .block(localized_tabs())
        .default_value(json!([
            {
                "blockName": "First block",
                "blockType": "localizedContent",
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
                "blockType": "localizedNumber",
                "number": 342,
            },
            {
                "blockName": "Sub-block demonstration",
                "blockType": "localizedSubBlocks",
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
            { "blockType": "localizedNoBlockname", "text": "Hello world" },
        ]))
        .required()
        .admin(FieldAdmin::new().init_collapsed(true))
        .localized()
        .into()
}

pub fn disable_sort() -> Field {
    blocks("disableSort")
        .block(localized_content())
        .block(localized_with_icon())
        .block(localized_no_blockname())
        .block(localized_number())
        .block(localized_sub_blocks())
        .block(localized_tabs())
        .default_value(json!([
            {
                "blockName": "First block",
                "blockType": "localizedContent",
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
                "blockType": "localizedNumber",
                "number": 342,
            },
            {
                "blockName": "Sub-block demonstration",
                "blockType": "localizedSubBlocks",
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
            { "blockType": "localizedNoBlockname", "text": "Hello world" },
        ]))
        .required()
        .admin(FieldAdmin::new().is_sortable(false))
        .localized()
        .into()
}

pub fn localized_blocks() -> Field {
    blocks("localizedBlocks")
        .block(localized_content())
        .block(localized_with_icon())
        .block(localized_no_blockname())
        .block(localized_number())
        .block(localized_sub_blocks())
        .block(localized_tabs())
        .default_value(json!([
            {
                "blockName": "First block",
                "blockType": "localizedContent",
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
                "blockType": "localizedNumber",
                "number": 342,
            },
            {
                "blockName": "Sub-block demonstration",
                "blockType": "localizedSubBlocks",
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
            { "blockType": "localizedNoBlockname", "text": "Hello world" },
        ]))
        .required()
        .localized()
        .into()
}

pub fn i18n_blocks() -> Field {
    blocks("i18nBlocks")
        .block(text_in_i18n_block())
        .label(Label::languages([("en", "Block en"), ("es", "Block es")]))
        .labels(Labels::new(
            Label::languages([("en", "Block en"), ("es", "Block es")]),
            Label::languages([("en", "Blocks en"), ("es", "Blocks es")]),
        ))
        .into()
}

fn text_in_i18n_block() -> Block {
    Block::new("textInI18nBlock")
        .field(text("text"))
        .graphql(GraphqlBlock {
            singular_name: Some("I18nText".into()),
        })
        .labels(Labels::new(
            Label::languages([("en", "Text en"), ("es", "Text es")]),
            Label::languages([("en", "Texts en"), ("es", "Texts es")]),
        ))
}

pub fn blocks_with_localized_array() -> Field {
    blocks("blocksWithLocalizedArray")
        .block(localized_array())
        .into()
}

fn localized_array() -> Block {
    Block::new("localizedArray").field(array("array").localized().field(text("text")))
}

pub fn blocks_with_similar_configs() -> Field {
    blocks("blocksWithSimilarConfigs")
        .block(block_a())
        .block(block_b())
        .block(group_block())
        .into()
}

fn block_a() -> Block {
    Block::new("block-a").field(array("items").field(text("title").required()))
}

fn block_b() -> Block {
    Block::new("block-b").field(array("items").field(text("title2").required()))
}

fn group_block() -> Block {
    Block::new("group-block").field(group("group").field(text("text")))
}

pub fn blocks_with_similar_group() -> Field {
    blocks("blocksWithSimilarGroup")
        .admin(FieldAdmin::new().description(
            "The purpose of this field is to test validateExistingBlockIsIdentical \
        works with similar blocks with group fields",
        ))
        .block(group_block())
        .block(block_b())
        .into()
}

pub fn blocks_with_min_rows() -> Field {
    blocks("blocksWithMinRows")
        .block(block_with_min_rows())
        .min_rows(2)
        .into()
}

fn block_with_min_rows() -> Block {
    Block::new("blockWithMinRows").field(text("blockTitle"))
}

pub fn custom_blocks() -> Field {
    blocks("customBlocks")
        .block(block_1())
        .block(block_2())
        .into()
}

fn block_1() -> Block {
    Block::new("block-1").field(text("block1Title"))
}

fn block_2() -> Block {
    Block::new("block-2").field(text("block2Title"))
}

pub fn ui_field() -> Field {
    ui("ui")
        .admin(FieldAdmin::new().components(FieldComponents {
            field: Some(
                "/collections/Blocks/components/AddCustomBlocks/index.js#AddCustomBlocks".into(),
            ),
            ..FieldComponents::default()
        }))
        .into()
}

pub fn relationship_blocks() -> Field {
    blocks("relationshipBlocks").block(relationships()).into()
}

fn relationships() -> Block {
    Block::new("relationships").field(relationship("relationship", "text-fields"))
}

pub fn block_with_labels() -> Field {
    blocks("blockWithLabels")
        .labels(Labels::new(
            Label::new(block_with_labels_singular),
            Label::new(block_with_labels_plural),
        ))
        .block(text_block())
        .into()
}

// Not ported yet: fields/collections/Blocks/index.ts:413
//
// ({ t }) => t('authentication:account')
fn block_with_labels_singular(_: I18n) -> String {
    String::new()
}

// Not ported yet: fields/collections/Blocks/index.ts:414
//
// ({ t }) => t('authentication:generate')
fn block_with_labels_plural(_: I18n) -> String {
    String::new()
}

fn text_block() -> Block {
    Block::new("text")
        .labels(Labels::new(
            Label::new(text_singular),
            Label::new(text_plural),
        ))
        .field(text("text"))
}

// Not ported yet: fields/collections/Blocks/index.ts:419
//
// ({ t }) => t('authentication:account')
fn text_singular(_: I18n) -> String {
    String::new()
}

// Not ported yet: fields/collections/Blocks/index.ts:420
//
// ({ t }) => t('authentication:generate')
fn text_plural(_: I18n) -> String {
    String::new()
}

pub fn deduplicated_blocks() -> Field {
    blocks("deduplicatedBlocks").block("ConfigBlockTest").into()
}

pub fn deduplicated_blocks2() -> Field {
    blocks("deduplicatedBlocks2")
        .block("ConfigBlockTest")
        .into()
}

fn shared_block() -> Block {
    Block::new("sharedBlock").field(
        text("inlineText")
            .after_change(inline_text_after_change)
            .after_read(inline_text_after_read)
            .before_change(inline_text_before_change)
            .before_validate(inline_text_before_validate),
    )
}

// Not ported yet: fields/collections/Blocks/index.ts:454
//
// ({ req, value }) => {
//   req.context.inlineBlockAfterChange = true
//   return value
// }
fn inline_text_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:454",
    ))
}

// Not ported yet: fields/collections/Blocks/index.ts:460
//
// ({ req, value }) => {
//   req.context.inlineBlockRead = true
//   return value
// }
fn inline_text_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:460",
    ))
}

// Not ported yet: fields/collections/Blocks/index.ts:466
//
// ({ req, value }) => {
//   req.context.inlineBlockBeforeChange = true
//   return value
// }
fn inline_text_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:466",
    ))
}

// Not ported yet: fields/collections/Blocks/index.ts:472
//
// ({ req, value }) => {
//   req.context.inlineBlockVisited = true
//   return value
// }
fn inline_text_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:472",
    ))
}

pub fn configuration() -> Field {
    blocks("configuration")
        .block("conditionalReference")
        .default_value(json!([{ "blockType": "conditionalReference" }]))
        .into()
}

pub fn show_conditional_fields() -> Field {
    checkbox("showConditionalFields").into()
}

pub fn conditional_group() -> Field {
    group("conditionalGroup")
        .field(
            blocks("conditionalConfiguration")
                .admin(FieldAdmin::new().condition(conditional_configuration_condition))
                .block("conditionalReference")
                .default_value(json!([{ "blockType": "conditionalReference" }])),
        )
        .into()
}

// Not ported yet: fields/collections/Blocks/index.ts:501
//
// (data) => Boolean(data.showConditionalFields)
fn conditional_configuration_condition(_: ConditionArgs) -> bool {
    true
}

pub fn show_inline_blocks() -> Field {
    checkbox("showInlineBlocks").into()
}

pub fn test_blocks() -> Field {
    blocks("testBlocks")
        .admin(FieldAdmin::new().condition(test_blocks_condition))
        .block(test_block())
        .default_value(json!([{ "blockType": "testBlock" }]))
        .max_rows(1)
        .min_rows(1)
        .required()
        .into()
}

// Not ported yet: fields/collections/Blocks/index.ts:516
//
// (data) => Boolean(data.showInlineBlocks)
fn test_blocks_condition(_: ConditionArgs) -> bool {
    true
}

fn test_block() -> Block {
    Block::new("testBlock")
        .field(text("testField"))
        .labels(Labels::new("Test Block", "Test Blocks"))
}

pub fn localized_references_localized_block() -> Field {
    blocks("localizedReferencesLocalizedBlock")
        .block("localizedTextReference")
        .localized()
        .into()
}

pub fn localized_references() -> Field {
    blocks("localizedReferences")
        .block("localizedTextReference2")
        .into()
}

pub fn grouped_blocks() -> Field {
    blocks("groupedBlocks")
        .admin(FieldAdmin::new().description("The purpose of this field is to test Block groups."))
        .block(block_with_group_one())
        .block(block_with_group_two())
        .block(block_with_localized_group())
        .block(block_without_group())
        .into()
}

fn block_with_group_one() -> Block {
    Block::new("blockWithGroupOne")
        .admin(BlockAdmin::new().group("Group"))
        .field(text("text"))
}

fn block_with_group_two() -> Block {
    Block::new("blockWithGroupTwo")
        .admin(BlockAdmin::new().group("Group"))
        .field(text("text"))
}

fn block_with_localized_group() -> Block {
    Block::new("blockWithLocalizedGroup")
        .admin(BlockAdmin::new().group(Label::languages([
            ("en", "Group in en"),
            ("es", "Group in es"),
        ])))
        .field(text("text"))
}

fn block_without_group() -> Block {
    Block::new("blockWithoutGroup").field(text("text"))
}

pub fn read_only() -> Field {
    blocks("readOnly")
        .admin(FieldAdmin::new().read_only(true))
        .default_value(json!([{ "blockType": "readOnlyBlock", "title": "readOnly" }]))
        .block(read_only_block())
        .into()
}

fn read_only_block() -> Block {
    Block::new("readOnlyBlock").field(text("title").default_value("readOnly"))
}

pub fn enabled_blocks() -> Field {
    text("enabledBlocks")
        .admin(FieldAdmin::new().description(
            "Change the value of this field to change the enabled blocks of \
        the blocksWithDynamicFilterOptions field. If it's empty, all \
        blocks are enabled.",
        ))
        .into()
}

pub fn blocks_with_dynamic_filter_options() -> Field {
    blocks("blocksWithDynamicFilterOptions")
        .filter_options(BlocksFilter::Function(Function::new(
            blocks_with_dynamic_filter_options_filter_options,
        )))
        .block(block_one())
        .block(block_two())
        .block(block_three())
        .into()
}

// Not ported yet: fields/collections/Blocks/index.ts:644
//
// ({ siblingData: _siblingData, data }) => {
//   const siblingData = _siblingData as { enabledBlocks: string }
//
//   if (siblingData?.enabledBlocks !== data?.enabledBlocks) {
//     // Just an extra assurance that the field is working as intended
//     throw new Error('enabledBlocks and siblingData.enabledBlocks must be identical')
//   }
//   return siblingData?.enabledBlocks?.length ? [siblingData.enabledBlocks] : true
// }
fn blocks_with_dynamic_filter_options_filter_options(
    _: FilterOptionsArgs,
) -> Result<Option<Vec<String>>> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:644",
    ))
}

fn block_one() -> Block {
    Block::new("blockOne").field(text("block1Text").validate(block1_text_validate))
}

// Not ported yet: fields/collections/Blocks/index.ts:660
//
// (value: any) => {
//   if (value === 'error') {
//     return 'error'
//   }
//   return true
// }
fn block1_text_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "fields/collections/Blocks/index.ts:660",
    ))
}

fn block_two() -> Block {
    Block::new("blockTwo").field(text("block2Text"))
}

fn block_three() -> Block {
    Block::new("blockThree").field(text("block3Text"))
}

pub fn blocks_with_filter_options() -> Field {
    blocks("blocksWithFilterOptions")
        .filter_options(BlocksFilter::Slugs(vec![
            "blockFour".into(),
            "blockFive".into(),
        ]))
        .block(block_four())
        .block(block_five())
        .block(block_six())
        .into()
}

fn block_four() -> Block {
    Block::new("blockFour").field(text("block1Text"))
}

fn block_five() -> Block {
    Block::new("blockFive").field(text("block2Text"))
}

fn block_six() -> Block {
    Block::new("blockSix").field(text("block3Text"))
}
