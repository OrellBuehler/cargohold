use cargohold::{Collection, Upload, text};

pub fn plain_media() -> Collection {
    Collection::new("file-versioned-plain-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .upload(Upload::new().static_dir("plain-media"))
        .versions(false)
}
