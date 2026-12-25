use cargohold::{
    AdminThumbnail, Collection, CollectionAdmin, Document, Select, SyncFunction, Upload, document,
    text,
};

pub fn media() -> Collection {
    Collection::new("media")
        .admin(CollectionAdmin::new().group("Dashboard Data"))
        .default_populate(Select(document! { "filename": true }))
        .field(text("previewURL"))
        .upload(
            Upload::new()
                .admin_thumbnail(AdminThumbnail::Function(SyncFunction::new(
                    media_admin_thumbnail,
                )))
                .mime_types(["image/*"]),
        )
}

// Not ported yet: dashboard/collections/Media.ts:16
//
// ({ doc }) => doc.previewURL
fn media_admin_thumbnail(_: Document) -> Option<String> {
    None
}
