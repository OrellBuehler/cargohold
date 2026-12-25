use cargohold::{Collection, Upload, text};

pub fn converted_media() -> Collection {
    Collection::new("file-versioned-converted-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .upload(Upload::new().static_dir("converted-media"))
        .versions(true)
}
