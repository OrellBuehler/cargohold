use cargohold::{Collection, CollectionVersions, text};

pub fn localized_drafts() -> Collection {
    Collection::new("localized-drafts")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").localized())
}
