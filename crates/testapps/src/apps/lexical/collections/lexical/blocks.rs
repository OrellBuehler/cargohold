use cargohold::{
    Access, Block, BlockAdmin, ConditionArgs, Error, FieldAdmin, FieldHookArgs, FieldHookOutput,
    FilterOptions, FilterOptionsArgs, Result, ValidateArgs, Validity, array, blocks, code, field,
    group,
    js::{Js, Prop},
    radio, relationship, rich_text,
    richtext::{blocks_feature, fixed_toolbar_feature, lexical},
    select, tab, tabs, text, textarea, upload,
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

fn depends_on_doc_data_filter_options(args: FilterOptionsArgs) -> Access {
    if !args.data.prop("title").is_truthy() {
        return Access::Allow;
    }
    Access::Where(field("text").equals(args.data.prop("title").cloned()))
}

fn depends_on_sibling_data_filter_options(args: FilterOptionsArgs) -> Access {
    if !args.sibling_data.prop("groupText").is_truthy() {
        return Access::Allow;
    }
    Access::Where(field("text").equals(args.sibling_data.prop("groupText").cloned()))
}

fn depends_on_block_data_filter_options(args: FilterOptionsArgs) -> Access {
    if !args.block_data.prop("text").is_truthy() {
        return Access::Allow;
    }
    Access::Where(field("text").equals(args.block_data.prop("text").cloned()))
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

fn text_depends_on_doc_data_validate(args: ValidateArgs) -> Validity {
    if args.data.prop("title").is("invalid") {
        return Validity::from("doc title cannot be invalid");
    }
    Validity::Valid
}

fn text_depends_on_sibling_data_validate(args: ValidateArgs) -> Validity {
    if args.sibling_data.prop("groupText").is("invalid") {
        return Validity::from("textDependsOnSiblingData sibling field cannot be invalid");
    }
    Validity::Valid
}

fn text_depends_on_block_data_validate(args: ValidateArgs) -> Validity {
    if args.block_data.prop("text").is("invalid") {
        return Validity::from("textDependsOnBlockData sibling field cannot be invalid");
    }
    Validity::Valid
}

pub fn async_hooks_block() -> Block {
    Block::new("asyncHooksBlock")
        .field(
            text("test1")
                .label("Text")
                .after_read(|args: FieldHookArgs| args.value.upper_case().to_json()),
        )
        .field(text("test2").label("Text").after_read(test2_after_read))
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
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.sibling_data.prop("layout").is("1")),
                )
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(1)
                .max_rows(1),
        )
        .field(
            array("columns2")
                .interface_name("BlockColumns")
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.sibling_data.prop("layout").is("2")),
                )
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(2)
                .max_rows(2),
        )
        .field(
            array("columns3")
                .interface_name("BlockColumns")
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| args.sibling_data.prop("layout").is("3")),
                )
                .field(text("text"))
                .field(array("subArray").field(text("requiredText").required()))
                .min_rows(3)
                .max_rows(3),
        )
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

pub fn rich_text_block() -> Block {
    Block::new("richTextBlock").field(rich_text("richTextField").editor(lexical().features_with(
        |args| {
            let mut features = args.default_features;
            features.extend([
                fixed_toolbar_feature().into(),
                blocks_feature().block(lexical_and_upload_block()).into(),
            ]);
            features
        },
    )))
}

fn lexical_and_upload_block() -> Block {
    Block::new("lexicalAndUploadBlock")
        .field(rich_text("subRichTextField").editor(lexical()))
        .field(upload("subUploadField", "uploads"))
}

pub fn upload_and_rich_text_block() -> Block {
    Block::new("uploadAndRichText")
        .field(upload("upload", "uploads").required())
        .field(rich_text("richText").editor(lexical()))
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

fn content_block() -> Block {
    Block::new("contentBlock").field(rich_text("richText").required().editor(lexical()))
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
