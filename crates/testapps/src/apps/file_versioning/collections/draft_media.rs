use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn draft_media() -> Collection {
    Collection::new("file-versioned-draft-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .upload(
            Upload::new()
                .files_required_on_create(false)
                .static_dir("draft-media"),
        )
        .versions(CollectionVersions::new().drafts(true))
}
