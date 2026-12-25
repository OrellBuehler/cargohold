use cargohold::{Collection, CollectionAdmin, text};

pub fn categories() -> Collection {
    Collection::new("categories")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .read_access(|_| true)
        .field(text("title"))
        .versions(false)
}
