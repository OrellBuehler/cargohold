use cargohold::{Block, Collection, array, blocks, group, text};

pub fn write_input() -> Collection {
    Collection::new("write-input")
        .field(text("title"))
        .field(blocks("layout").block(content()))
        .versions(true)
}

fn content() -> Block {
    Block::new("content").field(
        array("items")
            .field(group("settings").field(text("label")))
            .field(group("translations").localized().field(text("label"))),
    )
}
