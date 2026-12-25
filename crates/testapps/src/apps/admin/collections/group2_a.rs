use cargohold::{Collection, CollectionAdmin, text};

pub fn collection_group2_a() -> Collection {
    Collection::new("group-two-collection-ones")
        .admin(CollectionAdmin::new().group("One"))
        .field(text("title"))
        .versions(false)
}
