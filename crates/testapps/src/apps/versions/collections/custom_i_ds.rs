use cargohold::{Collection, CollectionAdmin, CollectionVersions, text};

pub fn custom_i_ds() -> Collection {
    Collection::new("custom-ids")
        .admin(
            CollectionAdmin::new()
                .default_columns(["id", "title", "createdAt"])
                .use_as_title("id"),
        )
        .field(text("id"))
        .field(text("title").label("Title"))
        .versions(CollectionVersions::new().drafts(false).max_per_doc(2))
}
