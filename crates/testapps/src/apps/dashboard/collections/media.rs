use cargohold::{
    AdminThumbnail, Collection, CollectionAdmin, Document, Select, SyncFunction, Upload, document,
    js::{Js, Prop},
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
                    |doc: Document| doc.prop("previewURL").string(),
                )))
                .mime_types(["image/*"]),
        )
}
