use cargohold::{Collection, CollectionAdmin, Label, text};

pub fn collection_not_in_view() -> Collection {
    Collection::new("not-in-view-collection")
        .admin(CollectionAdmin::new().group(Label::Hidden))
        .field(text("title"))
        .versions(false)
}
