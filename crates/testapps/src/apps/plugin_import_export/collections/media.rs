use cargohold::{Collection, Upload, text};

pub fn media() -> Collection {
    Collection::new("media")
        .upload(Upload::new().static_dir("uploads"))
        .field(text("alt"))
        .versions(false)
}
