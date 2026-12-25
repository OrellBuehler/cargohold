use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn simple_with_versions_collection() -> Collection {
    Collection::new("simple-with-versions")
        .admin(CollectionAdmin::new().use_as_title("fieldA"))
        .field(text("fieldA"))
        .field(text("fieldB"))
        .versions(CollectionVersions::new().drafts(true))
}
