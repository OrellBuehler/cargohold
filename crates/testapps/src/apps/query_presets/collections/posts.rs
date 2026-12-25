use cargohold::{Collection, CollectionAdmin, text};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text").group_by(true))
        .enable_query_presets(true)
        .lock_documents(false)
        .field(text("text"))
        .versions(false)
}
