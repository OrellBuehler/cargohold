use cargohold::{
    Block, Collection, CollectionAdmin, blocks, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

pub fn nested_block() -> Block {
    Block::new("nestedBlock").field(text("text"))
}

pub fn block_with_block_ref() -> Block {
    Block::new("blockWithBlockRef").field(blocks("nestedBlocks").block("nestedBlock"))
}

pub fn lexical_nested_blocks() -> Collection {
    Collection::new("lexical-nested-blocks")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(blocks_feature().block("blockWithBlockRef").into());
                features
            })),
        )
        .versions(false)
}
