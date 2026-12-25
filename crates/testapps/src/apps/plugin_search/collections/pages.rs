use cargohold::{Collection, CollectionAdmin, CollectionVersions, Labels, text};

pub fn pages() -> Collection {
    Collection::new("pages")
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").label("Title").required())
        .field(text("excerpt").label("Excerpt"))
}
