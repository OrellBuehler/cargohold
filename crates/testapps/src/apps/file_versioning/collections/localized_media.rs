use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn localized_media() -> Collection {
    Collection::new("file-versioned-localized-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt").localized())
        .upload(Upload::new().static_dir("localized-media"))
        .versions(CollectionVersions::new().drafts(true))
}
