use cargohold::{Autosave, Collection, CollectionVersions, Drafts, select, text};

pub fn autosave_with_multi_select_posts() -> Collection {
    Collection::new("autosave-multi-select-posts")
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(2000),
                ..Autosave::default()
            })),
        )
        .field(text("title").label("Title").required().unique().localized())
        .field(select("tag", ["blog", "essay", "portfolio"]).has_many(true))
}
