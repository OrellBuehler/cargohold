use cargohold::{Collection, Upload};

pub fn media_with_generate_file_url() -> Collection {
    Collection::new("media-with-generate-file-url")
        .upload(Upload::new().disable_local_storage(true))
        .versions(false)
}
