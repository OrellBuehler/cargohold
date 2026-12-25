use cargohold::{Collection, Upload};

pub fn request_variants_media() -> Collection {
    Collection::new("request-variants-media")
        .upload(Upload::new().static_dir("media"))
        .versions(false)
}
