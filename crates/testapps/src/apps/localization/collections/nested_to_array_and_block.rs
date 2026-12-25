use cargohold::{Block, Collection, array, blocks, text};

pub fn nested_to_array_and_block() -> Collection {
    Collection::new("nested")
        .field(blocks("blocks").block(block()))
        .field(
            array("topLevelArray")
                .field(text("localizedText").localized())
                .field(text("notLocalizedText")),
        )
        .field(
            array("topLevelArrayLocalized")
                .localized()
                .field(text("text")),
        )
        .versions(false)
}

fn block() -> Block {
    Block::new("block")
        .field(text("someText").localized())
        .field(
            array("array")
                .field(text("text").localized())
                .field(text("textNotLocalized")),
        )
}
