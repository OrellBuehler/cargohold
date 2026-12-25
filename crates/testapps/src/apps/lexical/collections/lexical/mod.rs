pub mod blocks;

use cargohold::{
    Block, BlockAdmin, Component, ConditionArgs, Error, FieldAccessArgs, FieldAdmin, FieldHookArgs,
    FieldHookOutput, Label, Result, ValidateArgs, Validity, array, checkbox, group, select, text,
    upload,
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
                .read_access(server_required_read_access)
                .validate(server_required_validate),
        )
        .field(checkbox("showRequiredGroup"))
        .field(
            group("requiredGroup")
                .admin(FieldAdmin::new().condition(required_group_condition))
                .field(text("text").required()),
        )
}

// Not ported yet: lexical/collections/Lexical/index.ts:134
//
// ({ siblingData }) => Boolean(siblingData?.showServerRequired)
fn server_required_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/index.ts:134",
    ))
}

// Not ported yet: lexical/collections/Lexical/index.ts:136
//
// (value, { siblingData }) =>
// !siblingData?.showServerRequired || Boolean(value) || 'Server-required value missing'
fn server_required_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "lexical/collections/Lexical/index.ts:136",
    ))
}

// Not ported yet: lexical/collections/Lexical/index.ts:147
//
// (_, siblingData) => Boolean(siblingData?.showRequiredGroup)
fn required_group_condition(_: ConditionArgs) -> bool {
    true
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
