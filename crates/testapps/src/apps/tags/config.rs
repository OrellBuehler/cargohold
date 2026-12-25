use cargohold::{
    Collection, CollectionAdmin, Config, FieldAdmin, FieldComponents, Labels, Position,
    TypescriptConfig, document, relationship, text, textarea,
};

fn tags() -> Collection {
    Collection::new("tags")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#FF10F0" },
                        "path": "/components/ColoredTagIcon.tsx#ColoredTagIcon",
                    },
                })
                .use_as_title("name"),
        )
        .field(text("name").required())
        .field(textarea("description"))
        .labels(Labels::new("Tag", "Tags"))
        .tags(true)
        .versions(false)
}

fn categories() -> Collection {
    Collection::new("categories")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#DFFF00" },
                        "path": "/components/ColoredTagIcon.tsx#ColoredTagIcon",
                    },
                })
                .use_as_title("name"),
        )
        .field(text("name").required())
        .labels(Labels::new("Category", "Categories"))
        .tags(true)
        .versions(false)
}

fn posts() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(textarea("content"))
        .field(
            relationship("_h_categories", "categories")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .has_many(false)
                .index()
                .label("Category"),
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
        .versions(false)
}

fn pages() -> Collection {
    Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(textarea("content"))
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
        .versions(false)
}

fn media() -> Collection {
    Collection::new("media")
        .admin(CollectionAdmin::new().use_as_title("filename"))
        .field(text("filename").required())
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
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .collection(categories())
        .collection(posts())
        .collection(pages())
        .collection(media())
        .collection(tags())
        .debug(true)
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
