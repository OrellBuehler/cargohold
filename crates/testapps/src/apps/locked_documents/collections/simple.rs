use cargohold::{Collection, CollectionAdmin, text};

pub fn simple_collection() -> Collection {
    Collection::new("simple")
        .admin(CollectionAdmin::new().use_as_title("fieldA"))
        .field(text("fieldA"))
        .field(text("fieldB"))
        .versions(false)
}
