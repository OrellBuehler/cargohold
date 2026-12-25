use cargohold::{Collection, CollectionAdmin, CollectionVersions, relationship, text};

pub fn pages() -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(false)
        .field(text("title"))
        .field(relationship("relatedPosts", "posts").has_many(true))
        .field(relationship("featuredPost", "posts"))
        .versions(CollectionVersions::new().drafts(true))
}
