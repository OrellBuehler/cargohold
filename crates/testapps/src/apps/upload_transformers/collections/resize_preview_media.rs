use cargohold::{Collection, FieldAdmin, FieldComponents, Upload, ui};

pub fn resize_preview_media() -> Collection {
    Collection::new("resize-preview-media")
        .field(
            ui("resizePreview").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/ResizePreviewMedia/components/ResizePreview/index.client.js#ResizePreviewField".into()),
                ..FieldComponents::default()
            })),
        )
        .upload(Upload::new().mime_types(["image/*"]).static_dir("media"))
        .versions(false)
}
