use cargohold::{Collection, Upload};

pub fn media2() -> Collection {
    Collection::new("media2")
        .upload(Upload::new().static_dir("collections/uploads2"))
        .versions(false)
}
