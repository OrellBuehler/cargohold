use cargohold::{Collection, CollectionVersions, Drafts, Labels, relationship, text};

pub fn versions() -> Collection {
    Collection::new("versions")
        .labels(Labels::new("Post With Versions", "Posts With Versions"))
        .field(text("title").required())
        .field(relationship("category", "categories"))
        .field(
            relationship("categoryVersion", "categories-versions").label("Category With Versions"),
        )
        .field(
            relationship("categoryVersions", "categories-versions")
                .has_many(true)
                .label("Categories With Versions (Has Many)"),
        )
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
}
