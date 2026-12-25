use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, FieldComponents, Position, checkbox, document, field,
    relationship, text,
};

fn folders() -> Collection {
    Collection::new("automatic-folders")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required())
        .folders(true)
}

fn automatic_pages() -> Collection {
    Collection::new("automatic-pages")
        .read_access(|_| field("visible").equals(true))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(checkbox("visible"))
        .field(
            relationship("_h_automatic-folders", "automatic-folders")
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
}

fn automatic_media() -> Collection {
    Collection::new("automatic-media")
        .read_access(|_| field("visible").equals(true))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(checkbox("visible"))
        .field(
            relationship("_h_automatic-folders", "automatic-folders")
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
}

pub fn automatic_contents_collections() -> Vec<Collection> {
    vec![folders(), automatic_pages(), automatic_media()]
}
