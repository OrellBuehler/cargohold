use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn pages_collection() -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .lock_documents(false)
        .field(text("text"))
        .versions(CollectionVersions::new().drafts(true))
}
