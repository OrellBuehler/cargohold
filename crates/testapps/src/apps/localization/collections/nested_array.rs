use cargohold::{
    Block, Collection, CollectionVersions, array, blocks, group, relationship, tabs, text,
    unnamed_tab,
};

pub fn nested_array() -> Collection {
    Collection::new("nested-arrays")
        .versions(CollectionVersions::new().drafts(true))
        .field(
            tabs().tab(
                unnamed_tab("My Tab")
                    .field(
                        array("arrayWithBlocks")
                            .localized()
                            .field(blocks("blocksWithinArray").block(some_block())),
                    )
                    .field(
                        array("arrayWithLocalizedRelation")
                            .db_name("arr_rel")
                            .field(
                                relationship("localizedRelation", "localized-posts").localized(),
                            ),
                    ),
            ),
        )
}

fn some_block() -> Block {
    Block::new("someBlock")
        .field(relationship("relationWithinBlock", "localized-posts"))
        .field(group("myGroup").field(text("text")))
}
