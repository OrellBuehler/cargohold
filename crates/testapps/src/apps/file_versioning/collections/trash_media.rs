use cargohold::{Collection, Upload, text};

pub fn trash_media() -> Collection {
    Collection::new("file-versioned-trash-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .trash(true)
        .upload(Upload::new().static_dir("trash-media"))
        .versions(true)
}
