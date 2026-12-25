pub mod blocks;

use cargohold::{
    Block, BlockAdmin, Component, ConditionArgs, Error, FieldAccessArgs, FieldAdmin, FieldHookArgs,
    FieldHookOutput, Label, Result, ValidateArgs, Validity, array, checkbox, group,
    js::{Js, Prop},
    select, text, upload,
};

pub fn my_block() -> Block {
    Block::new("myBlock").admin(BlockAdmin::new()).field(
        select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
    )
}

pub fn my_block_with_label() -> Block {
    Block::new("myBlockWithLabel")
        .admin(BlockAdmin::new().components([(
            "Label".to_string(),
            Component::from(
                "/collections/Lexical/blockComponents/LabelComponent.js#LabelComponent",
            ),
        )]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

pub fn my_block_with_block() -> Block {
    Block::new("myBlockWithBlock")
        .admin(BlockAdmin::new().components([(
            "Block".to_string(),
            Component::from(
                "/collections/Lexical/blockComponents/BlockComponent.js#BlockComponent",
            ),
        )]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

pub fn block_rsc() -> Block {
    Block::new("BlockRSC")
        .admin(BlockAdmin::new().components([(
            "Block".to_string(),
            Component::from(
                "/collections/Lexical/blockComponents/BlockComponentRSC.js#BlockComponentRSC",
            ),
        )]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
        .field(checkbox("showServerRequired"))
        .field(
            text("serverRequired")
                .read_access(|args: FieldAccessArgs| {
                    args.sibling_data.prop("showServerRequired").is_truthy()
                })
                .validate(|args: ValidateArgs| {
                    if !args.sibling_data.prop("showServerRequired").is_truthy()
                        || args.value.is_truthy()
                    {
                        Validity::Valid
                    } else {
                        Validity::from("Server-required value missing")
                    }
                }),
        )
        .field(checkbox("showRequiredGroup"))
        .field(
            group("requiredGroup")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("showRequiredGroup").is_truthy()
                }))
                .field(text("text").required()),
        )
}

pub fn my_block_with_block_and_label() -> Block {
    Block::new("myBlockWithBlockAndLabel")
        .admin(BlockAdmin::new().components([
            (
                "Block".to_string(),
                Component::from(
                    "/collections/Lexical/blockComponents/BlockComponent.js#BlockComponent",
                ),
            ),
            (
                "Label".to_string(),
                Component::from(
                    "/collections/Lexical/blockComponents/LabelComponent.js#LabelComponent",
                ),
            ),
        ]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

pub fn avatar_group() -> Block {
    Block::new("AvatarGroup")
        .interface_name("AvatarGroupBlock")
        .field(
            array("avatars")
                .min_rows(1)
                .max_rows(6)
                .field(upload("image", "uploads")),
        )
}

pub fn my_inline_block() -> Block {
    Block::new("myInlineBlock").admin(BlockAdmin::new()).field(
        select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
    )
}

pub fn my_inline_block_with_label() -> Block {
    Block::new("myInlineBlockWithLabel")
        .admin(BlockAdmin::new().components([(
            "Label".to_string(),
            Component::from(
                "/collections/Lexical/inlineBlockComponents/LabelComponent.js#LabelComponent",
            ),
        )]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

pub fn my_inline_block_with_block() -> Block {
    Block::new("myInlineBlockWithBlock")
        .admin(BlockAdmin::new().components([(
            "Block".to_string(),
            Component::from(
                "/collections/Lexical/inlineBlockComponents/BlockComponent.js#BlockComponent",
            ),
        )]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

pub fn my_inline_block_with_block_and_label() -> Block {
    Block::new("myInlineBlockWithBlockAndLabel")
        .admin(BlockAdmin::new().components([
            (
                "Block".to_string(),
                Component::from(
                    "/collections/Lexical/inlineBlockComponents/BlockComponent.js#BlockComponent",
                ),
            ),
            (
                "Label".to_string(),
                Component::from(
                    "/collections/Lexical/inlineBlockComponents/LabelComponent.js#LabelComponent",
                ),
            ),
        ]))
        .field(
            select("key", ["value1", "value2", "value3"]).label(Label::new(|_| "Key".to_string())),
        )
}

// Not ported yet: lexical/collections/Lexical/index.ts:411
//
// ({ data, req, siblingData }) => {
//   const yourSanitizedEditorConfig = sanitizeServerEditorConfig(
//     editorConfig,
//     req.payload.config,
//   )
//
//   const headlessEditor = createHeadlessEditor({
//     nodes: getEnabledNodes({
//       editorConfig: yourSanitizedEditorConfig,
//     }),
//   })
//
//   const yourEditorState: SerializedEditorState = siblingData.lexicalWithBlocks
//   try {
//     headlessEditor.update(
//       () => {
//         headlessEditor.setEditorState(headlessEditor.parseEditorState(yourEditorState))
//       },
//       { discrete: true },
//     )
//   } catch (e) {
//     /* empty */
//   }
//
//   // Export to markdown
//   let markdown: string = ''
//   headlessEditor.getEditorState().read(() => {
//     markdown = $convertToMarkdownString(
//       yourSanitizedEditorConfig?.features?.markdownTransformers,
//     )
//   })
//   return markdown
// }
pub fn lexical_with_blocks_markdown_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/index.ts:411",
    ))
}
