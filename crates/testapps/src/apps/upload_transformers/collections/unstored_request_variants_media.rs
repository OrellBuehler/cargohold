use cargohold::{Collection, Upload};

pub fn unstored_request_variants_media() -> Collection {
    Collection::new("unstored-request-variants-media")
        .upload(Upload::new().disable_local_storage(true))
        .versions(false)
}
