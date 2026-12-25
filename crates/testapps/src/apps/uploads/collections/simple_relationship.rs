use cargohold::{Collection, CollectionAdmin, text};

pub fn simple_relationship_collection() -> Collection {
    Collection::new("simple-relationship")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .versions(false)
}
