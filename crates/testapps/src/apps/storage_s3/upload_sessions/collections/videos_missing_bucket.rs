use cargohold::{Collection, Upload, document, text};

pub fn videos_missing_bucket() -> Collection {
    Collection::new("videos-missing-bucket")
        .field(text("title"))
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(false)
}
