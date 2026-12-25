use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn transformed_media() -> Collection {
    Collection::new("file-versioned-transformed-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .upload(
            Upload::new()
                .admin_thumbnail("small")
                .static_dir("transformed-media"),
        )
        .versions(CollectionVersions::new().max_per_doc(2))
}
