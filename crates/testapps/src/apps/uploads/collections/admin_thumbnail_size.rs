use cargohold::{Collection, Upload};

pub fn admin_thumbnail_size() -> Collection {
    Collection::new("admin-thumbnail-size")
        .upload(
            Upload::new()
                .static_dir("collections/AdminThumbnailSize/test/uploads/media")
                .admin_thumbnail("small"),
        )
        .versions(false)
}
