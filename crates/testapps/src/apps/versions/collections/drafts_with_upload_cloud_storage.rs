use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn drafts_with_upload_cloud_storage() -> Collection {
    Collection::new("draft-with-upload-cloud-storage")
        .field(text("alt"))
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .static_dir("collections/uploads-draft-cloud"),
        )
        .versions(CollectionVersions::new().drafts(true))
}
