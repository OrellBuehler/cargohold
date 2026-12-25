use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}
