use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn versioned_cloud_media() -> Collection {
    Collection::new("versioned-cloud-dynamic-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .read_versions_access(|_| true)
        .field(text("alt").localized())
        .field(text("storageMarker"))
        .field(text("prefix"))
        .upload(Upload::new().filename_compound_index(["filename", "prefix"]))
        .versions(CollectionVersions::new().drafts(true))
}
