use cargohold::{Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, text};

pub fn autosave_collection() -> Collection {
    Collection::new("autosave")
        .admin(CollectionAdmin::new().use_as_title("fieldA"))
        .field(text("fieldA"))
        .field(text("fieldB"))
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
}
