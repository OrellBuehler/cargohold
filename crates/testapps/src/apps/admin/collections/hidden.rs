use cargohold::{Collection, CollectionAdmin, Hidden, SyncFunction, text};

pub fn collection_hidden() -> Collection {
    Collection::new("hidden-collection")
        .admin(CollectionAdmin::new().hidden(Hidden::Function(SyncFunction::new(|_| true))))
        .field(text("title"))
        .versions(false)
}
