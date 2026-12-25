use cargohold::{Block, Collection, array, blocks, group, tab, tabs, text};

pub fn localized_within_localized() -> Collection {
    Collection::new("localized-within-localized")
        .field(
            tabs().tab(
                tab("myTab")
                    .label("My Tab")
                    .localized()
                    .field(text("shouldNotBeLocalized").localized()),
            ),
        )
        .field(
            array("myArray")
                .localized()
                .field(text("shouldNotBeLocalized").localized()),
        )
        .field(blocks("myBlocks").localized().block(my_block()))
        .field(
            group("myGroup")
                .localized()
                .field(text("shouldNotBeLocalized").localized()),
        )
        .versions(false)
}

fn my_block() -> Block {
    Block::new("myBlock").field(text("shouldNotBeLocalized").localized())
}
