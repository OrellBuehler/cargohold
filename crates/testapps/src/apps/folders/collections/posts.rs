use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, FieldComponents, Position, document, relationship,
    text, upload,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(upload("heroImage", "media"))
        .field(
            relationship("_h_payload-folders", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .trash(true)
        .versions(false)
}
