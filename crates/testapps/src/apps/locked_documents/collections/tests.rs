use cargohold::{Collection, CollectionAdmin, CollectionVersions, DocumentLocks, text};

pub fn tests_collection() -> Collection {
    Collection::new("tests")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .lock_documents(DocumentLocks { duration: 5 })
        .field(text("text"))
        .versions(CollectionVersions::new().drafts(true))
}
