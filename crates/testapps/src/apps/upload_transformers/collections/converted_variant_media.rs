use cargohold::{Collection, Upload};

pub fn converted_variant_media() -> Collection {
    Collection::new("converted-variant-media")
        .upload(Upload::new().mime_types(["image/png"]).static_dir("media"))
        .versions(false)
}
