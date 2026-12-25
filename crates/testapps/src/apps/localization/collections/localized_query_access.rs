use cargohold::{Collection, CollectionVersions, field, relationship, text};

pub fn localized_query_targets() -> Collection {
    Collection::new("localized-query-targets")
        .read_access(|_| field("category").not_equals("internal"))
        .field(text("title").localized())
        .field(text("category"))
}

pub fn localized_query_references() -> Collection {
    Collection::new("localized-query-references")
        .read_access(|_| true)
        .field(relationship("target", "localized-query-targets"))
        .versions(CollectionVersions::new().drafts(true))
}
