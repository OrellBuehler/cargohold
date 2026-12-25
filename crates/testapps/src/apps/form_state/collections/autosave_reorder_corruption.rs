use cargohold::{
    Block, Collection, CollectionVersions, Drafts, blocks, rich_text, richtext::lexical, tabs,
    text, unnamed_tab,
};

pub fn autosave_reorder_corruption() -> Collection {
    Collection::new("autosave-reorder-corruption")
        .versions(
            CollectionVersions::new()
                .max_per_doc(3)
                .drafts(Drafts::new().autosave(true)),
        )
        .field(text("name").required().unique())
        .field(blocks("layout").block(section()))
}

fn section() -> Block {
    Block::new("section").field(
        tabs().tab(
            unnamed_tab("Content")
                .field(text("title").required())
                .field(rich_text("content").editor(lexical())),
        ),
    )
}
