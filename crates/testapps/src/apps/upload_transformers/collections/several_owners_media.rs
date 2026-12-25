use cargohold::{Collection, Upload};

pub fn several_owners_media() -> Collection {
    Collection::new("several-owners-media")
        .upload(Upload::new().static_dir("media"))
        .versions(true)
}
