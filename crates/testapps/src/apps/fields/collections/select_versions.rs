use cargohold::{Block, Collection, CollectionVersions, Drafts, array, blocks, json, select};

pub fn select_versions_fields() -> Collection {
    Collection::new("select-versions-fields")
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(json("customJSON").label("Custom JSON"))
        .field(select("hasMany", ["a", "b", "c", "d"]).has_many(true))
        .field(array("array").field(select("hasManyArr", ["a", "b", "c"]).has_many(true)))
        .field(blocks("blocks").block(block()))
}

fn block() -> Block {
    Block::new("block").field(select("hasManyBlocks", ["a", "b", "c"]).has_many(true))
}
