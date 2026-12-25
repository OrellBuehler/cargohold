use cargohold::{Block, Collection, CollectionVersions, array, blocks, number, text};

pub fn versioned_posts_collection() -> Collection {
    Collection::new("versioned-posts")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("text"))
        .field(number("number"))
        .field(array("array").field(text("text")))
        .field(blocks("blocks").block(test()))
}

fn test() -> Block {
    Block::new("test").field(text("text"))
}
