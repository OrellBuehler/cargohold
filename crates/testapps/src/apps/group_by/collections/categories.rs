use cargohold::{Collection, CollectionAdmin, text};

pub fn categories_collection() -> Collection {
    Collection::new("categories")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .versions(false)
}
