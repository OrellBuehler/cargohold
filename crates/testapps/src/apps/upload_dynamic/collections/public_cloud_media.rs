use cargohold::{Collection, Upload};

pub fn public_cloud_media() -> Collection {
    Collection::new("public-cloud-dynamic-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(Upload::new().filename_compound_index(["filename", "prefix"]))
}
