use cargohold::{Collection, CollectionAdmin, text};

pub fn upload_two_collection() -> Collection {
    Collection::new("uploads-two")
        .admin(CollectionAdmin::new().default_document_layout("table"))
        .field(text("title"))
        .upload(true)
        .versions(false)
}
