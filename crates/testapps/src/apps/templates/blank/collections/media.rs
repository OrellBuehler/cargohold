use cargohold::{Collection, FieldAdmin, FieldComponents, Position, document, relationship, text};

pub fn media() -> Collection {
    Collection::new("media")
        .read_access(|_| true)
        .field(text("alt").required())
        .field(
            relationship("_h_folders", "folders")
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
        .field(
            relationship("_h_tags", "tags")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .has_many(true)
                .index()
                .label("Tags"),
        )
        .upload(true)
}
