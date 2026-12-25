use cargohold::{Collection, Upload, document, text};

use crate::apps::storage_azure::upload_sessions::collections::videos;

pub fn videos_missing_container() -> Collection {
    Collection::new("videos-missing-container")
        .create_access(videos::videos_create_access)
        .read_access(|_| true)
        .update_access(videos::videos_update_access)
        .field(text("title").required())
        .upload(
            Upload::new()
                .allow_restricted_file_types(true)
                .disable_local_storage(true)
                .transfer(
                    document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
                ),
        )
        .versions(false)
}
