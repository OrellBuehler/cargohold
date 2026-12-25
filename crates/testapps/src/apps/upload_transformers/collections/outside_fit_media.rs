use cargohold::{Collection, Upload};

pub fn outside_fit_media() -> Collection {
    Collection::new("outside-fit-media")
        .upload(Upload::new().mime_types(["image/*"]).static_dir("media"))
        .versions(false)
}
