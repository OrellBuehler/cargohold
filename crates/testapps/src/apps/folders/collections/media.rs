use cargohold::{
    AdminThumbnail, Collection, CollectionAdmin, ConditionArgs, Document, FieldAdmin,
    FieldComponents, Position, SyncFunction, Upload, document, relationship, text,
};

pub fn media() -> Collection {
    Collection::new("media")
        .field(text("testAdminThumbnail"))
        .field(
            relationship("_h_payload-folders", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .condition(h_payload_folders_condition)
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

// Not ported yet: folders/collections/Media/index.ts:16
//
// (data) => data?.testAdminThumbnail !== 'Hide Folder'
fn h_payload_folders_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: folders/collections/Media/index.ts:22
//
// ({ doc }) => {
//   if (doc.testAdminThumbnail && typeof doc.testAdminThumbnail === 'string') {
//     return doc.testAdminThumbnail
//   }
//   return null
// }
fn media_admin_thumbnail(_: Document) -> Option<String> {
    None
}
