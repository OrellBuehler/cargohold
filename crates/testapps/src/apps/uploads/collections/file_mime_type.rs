use cargohold::{Collection, CollectionAdmin, Upload, text};

pub fn file_mime_type() -> Collection {
    Collection::new("file-mime-type")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .upload(
            Upload::new()
                .mime_types(["application/pdf"])
                .static_dir("media"),
        )
        .field(text("title"))
        .versions(false)
}
