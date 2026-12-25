use cargohold::{
    Access, AccessArgs, Autosave, Collection, CollectionAdmin, CollectionSpecific,
    CollectionVersions, Config, Drafts, Error, FieldAdmin, FieldComponents, Hierarchy,
    HierarchyAdmin, Localization, Position, Result, TypescriptConfig, checkbox, document, field,
    relationship, text,
};

fn categories() -> Collection {
    Collection::new("categories")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#39FF14" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .use_as_title("name"),
        )
        .field(text("name").required())
        .hierarchy(
            Hierarchy::new()
                .admin(HierarchyAdmin {
                    inject_sidebar_tab: Some(false),
                    ..HierarchyAdmin::default()
                })
                .parent_field_name("parent"),
        )
        .versions(false)
}

fn pages() -> Collection {
    Collection::new("pages")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#FF1493" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(text("slug"))
        .hierarchy(
            Hierarchy::new()
                .parent_field_name("parent")
                .slug_field("slug"),
        )
        .versions(false)
}

fn regions() -> Collection {
    Collection::new("regions")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#ff0077" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .group("Geography")
                .use_as_title("name"),
        )
        .field(text("name").required())
        .hierarchy(Hierarchy::new().parent_field_name("parent"))
        .versions(false)
}

fn departments() -> Collection {
    Collection::new("departments")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#FF6600" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .use_as_title("deptName"),
        )
        .field(text("deptName").required())
        .hierarchy(
            Hierarchy::new()
                .parent_field_name("parentDept")
                .slug_path_field_name("_breadcrumbSlug")
                .title_path_field_name("_breadcrumbTitle"),
        )
        .versions(false)
}

fn divisions() -> Collection {
    Collection::new("divisions")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .hierarchy(
            Hierarchy::new()
                .admin(HierarchyAdmin {
                    tree_limit: Some(3),
                    ..HierarchyAdmin::default()
                })
                .parent_field_name("parent"),
        )
        .versions(false)
}

fn organizations() -> Collection {
    Collection::new("organizations")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#00BFFF" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(text("content"))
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
            relationship("restrictedFolder", "folders")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        })
                        .position(Position::Sidebar),
                )
                .label("Restricted folder"),
        )
        .hierarchy(Hierarchy::new().parent_field_name("parent"))
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(1000),
                ..Autosave::default()
            })),
        )
}

fn folders() -> Collection {
    Collection::new("folders")
        .trash(true)
        .delete_access(folders_delete_access)
        .update_access(|_| field("isLocked").not_equals(true))
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "clientProps": { "color": "#BF00FF" },
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                    },
                })
                .default_columns(["name", "parentFolder"])
                .use_as_title("name"),
        )
        .field(text("name").required())
        .field(checkbox("isLocked"))
        .folders(
            Hierarchy::new()
                .collection_specific(CollectionSpecific {
                    field_name: Some("allowedTypes".into()),
                })
                .parent_field_name("parentFolder"),
        )
        .versions(false)
}

// Not ported yet: hierarchy/config.ts:200
//
// ({ req }) => req.user?.email !== 'hierarchy-no-delete@payloadcms.com'
fn folders_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("hierarchy/config.ts:200"))
}

fn folder_tag_documents() -> Collection {
    Collection::new("folder-tag-documents")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(
            relationship("_h_folders", "folders")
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

fn products() -> Collection {
    Collection::new("products")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": {
                        "path": "/components/ColoredDiagramIcon.tsx#ColoredDiagramIcon",
                        "serverProps": { "color": "#FFFF00" },
                    },
                })
                .default_columns(["name", "parentFolder"])
                .use_as_title("name"),
        )
        .field(text("name").localized().required())
        .field(text("description").localized())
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
        .hierarchy(Hierarchy::new().parent_field_name("parent"))
        .versions(CollectionVersions::new().drafts(true))
}

pub fn config(config: Config) -> Config {
    config
        .collection(categories())
        .collection(departments())
        .collection(divisions())
        .collection(folders())
        .collection(folder_tag_documents())
        .collection(organizations())
        .collection(pages())
        .collection(products())
        .collection(regions())
        .debug(true)
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
