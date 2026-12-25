use cargohold::{Collection, CollectionAdmin, text};

pub fn collection1() -> Collection {
    Collection::new("collection-1")
        .field(text("name"))
        .admin(CollectionAdmin::new().use_as_title("name"))
        .versions(false)
}
