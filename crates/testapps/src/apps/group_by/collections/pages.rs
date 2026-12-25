use cargohold::{Collection, CollectionAdmin, text};

pub fn pages_collection() -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .field(text("title"))
        .versions(false)
}
