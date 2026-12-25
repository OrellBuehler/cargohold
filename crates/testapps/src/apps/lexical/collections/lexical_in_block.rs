use cargohold::{
    Block, Collection, FieldAdmin, blocks, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

pub fn lexical_in_block() -> Collection {
    Collection::new("LexicalInBlock")
        .field(
            rich_text("content")
                .editor(lexical().feature(blocks_feature().block(block_in_lexical()))),
        )
        .field(blocks("blocks").block(lexical_in_block2()))
        .versions(false)
}

fn block_in_lexical() -> Block {
    Block::new("blockInLexical").field(
        rich_text("lexicalInBlock")
            .label("My Label")
            .required()
            .editor(lexical())
            .admin(FieldAdmin::new().description("Some Description")),
    )
}

fn lexical_in_block2() -> Block {
    Block::new("lexicalInBlock2").field(
        rich_text("lexical")
            .editor(lexical().feature(blocks_feature().inline_block(inline_block_in_lexical()))),
    )
}

fn inline_block_in_lexical() -> Block {
    Block::new("inlineBlockInLexical").field(text("text"))
}
