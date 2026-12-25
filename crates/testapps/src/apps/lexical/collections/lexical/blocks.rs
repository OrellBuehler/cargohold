use cargohold::{
    Access, Block, BlockAdmin, ConditionArgs, Error, FieldAdmin, FieldHookArgs, FieldHookOutput,
    FilterOptions, FilterOptionsArgs, Result, ValidateArgs, Validity, array, blocks, code, group,
    radio, relationship, rich_text, select, tab, tabs, text, textarea, upload,
};

pub fn filter_options_block() -> Block {
    Block::new("filterOptionsBlock").field(text("text")).field(
        group("group")
            .field(text("groupText"))
            .field(
                relationship("dependsOnDocData", "text-fields")
                    .filter_options(FilterOptions::function(depends_on_doc_data_filter_options)),
            )
            .field(
                relationship("dependsOnSiblingData", "text-fields").filter_options(
                    FilterOptions::function(depends_on_sibling_data_filter_options),
                ),
            )
            .field(
                relationship("dependsOnBlockData", "text-fields").filter_options(
                    FilterOptions::function(depends_on_block_data_filter_options),
                ),
            ),
    )
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:36
//
// ({ data }) => {
//   if (!data.title) {
//     return true
//   }
//   return {
//     text: {
//       equals: data.title,
//     },
//   }
// }
fn depends_on_doc_data_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:36",
    ))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:51
//
// ({ siblingData }) => {
//   // @ts-expect-error
//   if (!siblingData?.groupText) {
//     return true
//   }
//   return {
//     text: {
//       equals: (siblingData as any)?.groupText,
//     },
//   }
// }
fn depends_on_sibling_data_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:51",
    ))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:67
//
// ({ blockData }) => {
//   if (!blockData?.text) {
//     return true
//   }
//   return {
//     text: {
//       equals: blockData?.text,
//     },
//   }
// }
fn depends_on_block_data_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:67",
    ))
}

pub fn validation_block() -> Block {
    Block::new("validationBlock").field(text("text")).field(
        group("group")
            .field(text("groupText"))
            .field(text("textDependsOnDocData").validate(text_depends_on_doc_data_validate))
            .field(text("textDependsOnSiblingData").validate(text_depends_on_sibling_data_validate))
            .field(text("textDependsOnBlockData").validate(text_depends_on_block_data_validate)),
    )
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:101
//
// (value, { data }) => {
//   if ((data as any)?.title === 'invalid') {
//     return 'doc title cannot be invalid'
//   }
//   return true
// }
fn text_depends_on_doc_data_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:101",
    ))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:111
//
// (value, { siblingData }) => {
//   if ((siblingData as any)?.groupText === 'invalid') {
//     return 'textDependsOnSiblingData sibling field cannot be invalid'
//   }
// }
fn text_depends_on_sibling_data_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:111",
    ))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:120
//
// (value, { blockData }) => {
//   if ((blockData as any)?.text === 'invalid') {
//     return 'textDependsOnBlockData sibling field cannot be invalid'
//   }
// }
fn text_depends_on_block_data_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:120",
    ))
}

pub fn async_hooks_block() -> Block {
    Block::new("asyncHooksBlock")
        .field(text("test1").label("Text").after_read(test1_after_read))
        .field(text("test2").label("Text").after_read(test2_after_read))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:140
//
// ({ value }) => {
//   return value?.toUpperCase()
// }
fn test1_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:140",
    ))
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:152
//
// async ({ value }) => {
//   const valuenew = await asyncFunction(value)
//   return valuenew
// }
fn test2_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/blocks.ts:152",
    ))
}

pub fn conditional_layout_block() -> Block {
    Block::new("conditionalLayout")
        .field(
            select("layout", ["1", "2", "3"])
                .label("Layout")
                .default_value("1")
                .required(),
        )
        .field(
            array("columns")
                .interface_name("BlockColumns")
                .admin(FieldAdmin::new().condition(columns_condition))
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(1)
                .max_rows(1),
        )
        .field(
            array("columns2")
                .interface_name("BlockColumns")
                .admin(FieldAdmin::new().condition(columns2_condition))
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(2)
                .max_rows(2),
        )
        .field(
            array("columns3")
                .interface_name("BlockColumns")
                .admin(FieldAdmin::new().condition(columns3_condition))
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(3)
                .max_rows(3),
        )
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:200
//
// (data, siblingData) => {
//   return ['1'].includes(siblingData.layout)
// }
fn columns_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:210
//
// (data, siblingData) => {
//   return ['2'].includes(siblingData.layout)
// }
fn columns2_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: lexical/collections/Lexical/blocks.ts:220
//
// (data, siblingData) => {
//   return ['3'].includes(siblingData.layout)
// }
fn columns3_condition(_: ConditionArgs) -> bool {
    true
}

pub fn text_block() -> Block {
    Block::new("textRequired").field(text("text").required())
}

pub fn radio_buttons_block() -> Block {
    Block::new("radioButtons")
        .interface_name("LexicalBlocksRadioButtonsBlock")
        .field(radio(
            "radioButtons",
            [
                ("option1", "Option 1"),
                ("option2", "Option 2"),
                ("option3", "Option 3"),
            ],
        ))
}

// Not ported yet: rich_text_field: editor (lexicalEditor), lexical/collections/Lexical/blocks.ts:272
pub fn rich_text_block() -> Block {
    Block::new("richTextBlock").field(rich_text("richTextField"))
}

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/Lexical/blocks.ts:313
pub fn upload_and_rich_text_block() -> Block {
    Block::new("uploadAndRichText")
        .field(upload("upload", "uploads").required())
        .field(rich_text("richText"))
}

pub fn relationship_has_many_block() -> Block {
    Block::new("relationshipHasManyBlock").field(
        relationship("rel", ["text-fields", "uploads"])
            .has_many(true)
            .required(),
    )
}

pub fn relationship_block() -> Block {
    Block::new("relationshipBlock").field(relationship("rel", "uploads").required())
}

pub fn select_field_block() -> Block {
    Block::new("select").field(select(
        "select",
        [
            ("option1", "Option 1"),
            ("option2", "Option 2"),
            ("option3", "Option 3"),
            ("option4", "Option 4"),
            ("option5", "Option 5"),
        ],
    ))
}

pub fn sub_block_block() -> Block {
    Block::new("subBlockLexical").field(
        blocks("subBlocksLexical")
            .block(content_block())
            .block(text_area())
            .block(select_field_block()),
    )
}

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/Lexical/blocks.ts:389
fn content_block() -> Block {
    Block::new("contentBlock").field(rich_text("richText").required())
}

fn text_area() -> Block {
    Block::new("textArea").field(textarea("content").required())
}

pub fn tab_block() -> Block {
    Block::new("tabBlock").field(
        tabs()
            .tab(tab("tab1").label("Tab1").field(text("text1")))
            .tab(tab("tab2").label("Tab2").field(text("text2"))),
    )
}

pub fn code_block() -> Block {
    Block::new("code").field(code("code"))
}

pub fn no_block_name_block() -> Block {
    Block::new("noBlockName")
        .field(text("text"))
        .admin(BlockAdmin::new().disable_block_name(true))
}
