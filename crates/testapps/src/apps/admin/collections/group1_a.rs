use cargohold::{Collection, CollectionAdmin, text};

pub fn collection_group1_a() -> Collection {
    Collection::new("group-one-collection-ones")
        .admin(CollectionAdmin::new().group("One"))
        .field(text("title"))
        .versions(false)
}
