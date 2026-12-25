use cargohold::{Block, Collection, blocks, rich_text};

pub fn rich_text_collection() -> Collection {
    Collection::new("rich-text")
        .field(blocks("blocks").block(rich_text_block()))
        .versions(false)
}

fn rich_text_block() -> Block {
    Block::new("richText").field(rich_text("richText"))
}
