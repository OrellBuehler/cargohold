use cargohold::{
    Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, text, textarea,
};

pub fn autosave_global() -> Collection {
    Collection::new("autosave-global")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Tenant Globals"),
        )
        .field(text("title").label("Title").required())
        .field(textarea("description"))
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
}
