use cargohold::{Collection, Upload};

pub fn media() -> Collection {
    Collection::new("media")
        .upload(Upload::new().static_dir("collections/uploads-media"))
        .versions(false)
}
