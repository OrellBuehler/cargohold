use cargohold::{
    AdminThumbnail, Collection, CollectionAdmin, ConditionArgs, Document, FieldAdmin,
    FieldComponents, Position, SyncFunction, Upload, document,
    js::{Js, Prop},
    relationship, text,
};

pub fn media() -> Collection {
    Collection::new("media")
        .field(text("testAdminThumbnail"))
        .field(
            relationship("_h_payload-folders", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .condition(|args: ConditionArgs| {
                            !args.data.prop("testAdminThumbnail").is("Hide Folder")
                        })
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
        .upload(
            Upload::new().admin_thumbnail(AdminThumbnail::Function(SyncFunction::new(
                media_admin_thumbnail,
            ))),
        )
        .admin(CollectionAdmin::new().components(document! {
            "views": {
                "conflictingView": {
                    "Component": "/components/ConflictingView/index.js#ConflictingView",
                    "exact": true,
                    "path": "/payload-folders",
                },
            },
        }))
        .versions(false)
}

fn media_admin_thumbnail(doc: Document) -> Option<String> {
    if doc.prop("testAdminThumbnail").is_truthy()
        && doc.prop("testAdminThumbnail").type_of() == "string"
    {
        return doc.prop("testAdminThumbnail").string();
    }
    None
}
