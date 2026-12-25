use cargohold::{Collection, Upload, text};

pub fn public_cloud_media() -> Collection {
    Collection::new("public-cloud-dynamic-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("prefix"))
        .upload(Upload::new().filename_compound_index(["filename", "prefix"]))
}
