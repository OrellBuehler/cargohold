use cargohold::{Collection, Upload};

pub fn image_hook_media() -> Collection {
    Collection::new("image-hook-media")
        .upload(Upload::new().mime_types(["image/*"]).static_dir("media"))
        .versions(false)
}
