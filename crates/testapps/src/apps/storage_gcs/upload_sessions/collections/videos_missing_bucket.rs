use cargohold::{Collection, Upload, document, text};

use crate::apps::storage_gcs::upload_sessions::collections::videos;

pub fn videos_missing_bucket() -> Collection {
    Collection::new("videos-missing-bucket")
        .create_access(videos::videos_create_access)
        .read_access(|_| true)
        .update_access(videos::videos_update_access)
        .field(text("title").required())
        .upload(
            Upload::new().disable_local_storage(true).transfer(
                document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
            ),
        )
        .versions(false)
}
