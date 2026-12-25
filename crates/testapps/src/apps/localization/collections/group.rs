use cargohold::{Block, Collection, array, blocks, group, row, text};

pub fn groups() -> Collection {
    Collection::new("groups")
        .field(
            group("groupLocalizedRow")
                .localized()
                .field(row().field(text("text"))),
        )
        .field(group("groupLocalized").field(text("title")).localized())
        .field(group("group").field(text("title").localized()))
        .field(
            group("deep")
                .field(array("array").field(text("title").localized()))
                .field(blocks("blocks").block(first())),
        )
        .versions(false)
}

fn first() -> Block {
    Block::new("first").field(text("title").localized())
}
