use cargohold::{Collection, CollectionVersions, group, text};

pub fn no_localized_fields_collection() -> Collection {
    Collection::new("no-localized-fields")
        .versions(CollectionVersions::new().drafts(true))
        .field(text("text"))
        .field(group("group").field(group("en").field(text("text"))))
}
