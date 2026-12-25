use cargohold::{Collection, Upload};

pub fn media_header_only_with_sizes() -> Collection {
    Collection::new("media-header-only-with-sizes")
        .upload(Upload::new().disable_local_storage(true))
        .versions(true)
}
