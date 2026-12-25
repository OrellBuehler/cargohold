use cargohold::{Collection, Upload, text};

use crate::apps::storage_azure::client_uploads::config;

pub fn media() -> Collection {
    Collection::new("media")
        .upload(
            Upload::new()
                .modify_response_headers(config::media_modify_response_headers)
                .disable_local_storage(true),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
