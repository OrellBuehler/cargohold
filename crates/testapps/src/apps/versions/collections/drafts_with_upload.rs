use cargohold::{Collection, CollectionVersions, Upload, text};

pub fn drafts_with_upload() -> Collection {
    Collection::new("draft-with-upload")
        .upload(Upload::new().static_dir("collections/uploads-draft"))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("alt"))
}
