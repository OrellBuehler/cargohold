use cargohold::{Collection, Upload};

pub fn media_header_only() -> Collection {
    Collection::new("media-header-only")
        .upload(Upload::new().disable_local_storage(true))
        .versions(true)
}
