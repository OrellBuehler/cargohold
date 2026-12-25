use cargohold::{Collection, CollectionVersions, Labels, join, text};

pub fn categories_versions() -> Collection {
    Collection::new("categories-versions")
        .labels(Labels::new(
            "Category With Versions",
            "Categories With Versions",
        ))
        .field(text("title"))
        .field(join("relatedVersions", "versions", "categoryVersion"))
        .field(join("relatedVersionsMany", "versions", "categoryVersions"))
        .versions(CollectionVersions::new().drafts(true))
}
