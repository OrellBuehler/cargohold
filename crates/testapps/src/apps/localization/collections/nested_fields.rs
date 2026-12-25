use cargohold::{Block, Collection, array, blocks, number, relationship, select, text};

pub fn nested_fields() -> Collection {
    Collection::new("nested-field-tables")
        .field(
            array("array")
                .localized()
                .field(relationship("relation", ["localized-posts"]))
                .field(relationship("hasManyRelation", "localized-posts").has_many(true))
                .field(relationship("hasManyPolyRelation", ["localized-posts"]).has_many(true))
                .field(select("select", ["one", "two", "three"]).has_many(true))
                .field(number("number").has_many(true))
                .field(text("text").has_many(true)),
        )
        .field(blocks("blocks").localized().block(block()))
        .versions(false)
}

fn block() -> Block {
    Block::new("block")
        .field(blocks("nestedBlocks").block(content()))
        .field(array("array").field(relationship("relation", ["localized-posts"])))
}

fn content() -> Block {
    Block::new("content").field(relationship("relation", ["localized-posts"]))
}
