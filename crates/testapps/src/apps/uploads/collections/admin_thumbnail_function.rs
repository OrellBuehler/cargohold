use cargohold::{AdminThumbnail, Collection, SyncFunction, Upload};

pub fn admin_thumbnail_function() -> Collection {
    Collection::new("admin-thumbnail-function")
        .upload(
            Upload::new()
                .static_dir("collections/AdminThumbnailFunction/test/uploads/media")
                .admin_thumbnail(AdminThumbnail::Function(SyncFunction::new(|_| {
                    Some("https://raw.githubusercontent.com/payloadcms/website/refs/heads/main/public/images/universal-truth.jpg".to_string())
                }))),
        )
        .versions(false)
}
