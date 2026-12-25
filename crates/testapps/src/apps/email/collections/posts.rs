use cargohold::{Collection, CollectionAdmin, CollectionVersions, row, text, upload};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text"))
        .field(row())
        .field(
            upload("associatedMedia", "media")
                .create_access(|_| true)
                .update_access(|_| false),
        )
        .versions(CollectionVersions::new().drafts(true))
}
