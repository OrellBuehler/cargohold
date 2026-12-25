use cargohold::{Collection, Upload};

pub fn media_with_custom_url() -> Collection {
    Collection::new("media-with-custom-url")
        .upload(Upload::new().disable_local_storage(true))
        .versions(false)
}
