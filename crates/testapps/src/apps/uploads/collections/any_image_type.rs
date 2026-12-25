use cargohold::{Collection, CollectionAdmin, Upload};

pub fn any_image_type_collection() -> Collection {
    Collection::new("any-images")
        .upload(
            Upload::new()
                .static_dir("with-any-image-type")
                .mime_types(["image/*"]),
        )
        .admin(CollectionAdmin::new().enable_rich_text_relationship(false))
        .versions(false)
}
