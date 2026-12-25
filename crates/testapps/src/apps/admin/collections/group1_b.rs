use cargohold::{Collection, CollectionAdmin, text};

pub fn collection_group1_b() -> Collection {
    Collection::new("group-one-collection-twos")
        .admin(CollectionAdmin::new().group("One"))
        .field(text("title"))
        .versions(false)
}
