use cargohold::{Collection, CollectionAdmin, text};

pub fn collection_group2_b() -> Collection {
    Collection::new("group-two-collection-twos")
        .admin(CollectionAdmin::new().group("One"))
        .field(text("title"))
        .versions(false)
}
