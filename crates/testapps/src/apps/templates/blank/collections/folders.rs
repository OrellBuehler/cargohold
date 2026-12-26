use cargohold::{Collection, CollectionAdmin, text};

pub fn folders() -> Collection {
    Collection::new("folders")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .folders(true)
        .field(text("name").required())
}
