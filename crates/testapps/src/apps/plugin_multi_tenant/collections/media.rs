use cargohold::{Collection, CollectionAdmin, text};

pub fn media() -> Collection {
    Collection::new("media")
        .admin(CollectionAdmin::new().use_as_title("filename"))
        .field(text("alt"))
        .upload(true)
        .versions(false)
}
