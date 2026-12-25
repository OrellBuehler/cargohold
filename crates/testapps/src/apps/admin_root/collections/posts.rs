use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text"))
        .versions(CollectionVersions::new().drafts(true))
}
