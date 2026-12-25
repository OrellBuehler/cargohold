use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn localized() -> Collection {
    Collection::new("localized")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").localized())
}
