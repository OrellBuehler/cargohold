use cargohold::{Block, Collection, CollectionVersions, array, blocks, relationship, text};

pub fn localized_posts() -> Collection {
    Collection::new("localized-posts")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("text").localized())
        .field(text("description").localized())
        .field(
            blocks("blocks")
                .block(block())
                .block(localized_text_block()),
        )
}

fn block() -> Block {
    Block::new("block").field(
        array("array")
            .localized()
            .field(relationship("relationship", "posts").localized()),
    )
}

fn localized_text_block() -> Block {
    Block::new("localizedTextBlock").field(text("blockText").localized())
}
