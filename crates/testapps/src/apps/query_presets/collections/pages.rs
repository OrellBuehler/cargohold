use cargohold::{Collection, CollectionAdmin, relationship, text};

pub fn pages() -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .enable_query_presets(true)
        .lock_documents(false)
        .field(text("text"))
        .field(relationship("postsRelationship", "posts").has_many(true))
        .versions(false)
}
