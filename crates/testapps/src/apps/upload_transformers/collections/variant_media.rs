use cargohold::{Collection, Upload};

pub fn variant_media() -> Collection {
    Collection::new("variant-media")
        .upload(Upload::new().mime_types(["image/*"]).static_dir("media"))
        .versions(false)
}
