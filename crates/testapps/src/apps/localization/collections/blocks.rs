use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, Drafts, array, blocks, group, tabs,
    text, unnamed_tab,
};

pub fn blocks_collection() -> Collection {
    Collection::new("blocks-fields")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(text("title").localized())
        .field(
            tabs().tab(
                unnamed_tab("Tab").field(
                    blocks("tabContent")
                        .label("Content")
                        .localized()
                        .block(block_inside_tab()),
                ),
            ),
        )
        .field(
            blocks("content")
                .label("Content")
                .localized()
                .block(block_inside_block()),
        )
}

fn block_inside_tab() -> Block {
    Block::new("blockInsideTab").field(text("text"))
}

fn block_inside_block() -> Block {
    Block::new("blockInsideBlock")
        .field(text("text"))
        .field(blocks("content").block(text_block()))
        .field(array("array").field(group("link").field(text("label"))))
}

fn text_block() -> Block {
    Block::new("textBlock").field(text("text"))
}
