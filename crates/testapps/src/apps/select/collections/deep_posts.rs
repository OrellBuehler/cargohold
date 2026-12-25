use cargohold::{Block, Collection, array, blocks, group, number, text};

pub fn deep_posts_collection() -> Collection {
    Collection::new("deep-posts")
        .field(
            group("group")
                .field(
                    array("array")
                        .field(group("group").field(text("text")).field(number("number"))),
                )
                .field(blocks("blocks").block(block())),
        )
        .field(
            array("arrayTop").field(text("text")).field(
                array("arrayNested")
                    .field(text("text"))
                    .field(number("number")),
            ),
        )
        .versions(false)
}

fn block() -> Block {
    Block::new("block")
        .field(text("text"))
        .field(number("number"))
}
