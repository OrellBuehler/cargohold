use cargohold::{Block, Collection, CollectionAdmin, array, blocks, group, number, select, text};

pub fn localized_posts_collection() -> Collection {
    Collection::new("localized-posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").localized())
        .field(number("number").localized())
        .field(select("select", ["a", "b"]))
        .field(select("selectMany", ["a", "b"]).has_many(true))
        .field(
            group("group")
                .localized()
                .field(text("text"))
                .field(number("number")),
        )
        .field(
            group("groupSecond")
                .field(text("text").localized())
                .field(number("number")),
        )
        .field(
            array("array")
                .localized()
                .field(text("text"))
                .field(number("number")),
        )
        .field(
            array("arraySecond")
                .field(text("text").localized())
                .field(number("number")),
        )
        .field(blocks("blocks").localized().block(intro()).block(cta()))
        .field(blocks("blocksSecond").block(first()).block(second()))
        .versions(false)
}

fn intro() -> Block {
    Block::new("intro")
        .field(text("text"))
        .field(text("introText"))
}

fn cta() -> Block {
    Block::new("cta").field(text("text")).field(text("ctaText"))
}

fn first() -> Block {
    Block::new("first")
        .field(text("text"))
        .field(text("firstText").localized())
}

fn second() -> Block {
    Block::new("second")
        .field(text("text").localized())
        .field(text("secondText"))
}
