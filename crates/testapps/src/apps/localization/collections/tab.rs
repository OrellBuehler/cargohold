use cargohold::{Block, Collection, array, blocks, group, tab, tabs, text};

pub fn tabs_collection() -> Collection {
    Collection::new("tabs")
        .field(
            tabs()
                .tab(
                    tab("tabLocalized")
                        .localized()
                        .field(text("title"))
                        .field(array("array").field(text("title")))
                        .field(group("group").field(text("heading"))),
                )
                .tab(tab("tab").field(text("title").localized()))
                .tab(
                    tab("deep")
                        .field(array("array").field(text("title").localized()))
                        .field(blocks("blocks").block(first())),
                ),
        )
        .versions(false)
}

fn first() -> Block {
    Block::new("first").field(text("title").localized())
}
