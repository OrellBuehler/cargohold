use cargohold::{
    Collection, FieldAdmin, FieldComponents, Position, Upload, document, relationship, rich_text,
    text,
};

use crate::apps::templates::website::src::access::authenticated;

// Not ported yet: caption: editor (lexicalEditor), src/collections/Media.ts:36
pub fn media() -> Collection {
    Collection::new("media")
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(|_| true)
        .update_access(authenticated::authenticated)
        .field(text("alt"))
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
        .field(rich_text("caption"))
        .upload(
            Upload::new()
                .static_dir("../public/media")
                .admin_thumbnail("thumbnail"),
        )
}
