use cargohold::{Collection, Upload};

pub fn media_with_prefix() -> Collection {
    Collection::new("media-with-prefix")
        .upload(Upload::new().disable_local_storage(false))
        .versions(false)
}
