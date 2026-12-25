use cargohold::{
    Autosave, Block, Collection, CollectionVersions, Drafts, rich_text,
    richtext::{blocks_feature, lexical},
};

pub fn lexical_autosave_block() -> Collection {
    Collection::new("lexical-autosave-block")
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
        .field(
            rich_text("content")
                .editor(lexical().feature(blocks_feature().block(block_with_rich_text()))),
        )
}

fn block_with_rich_text() -> Block {
    Block::new("blockWithRichText").field(rich_text("nestedRichText").editor(lexical()))
}
