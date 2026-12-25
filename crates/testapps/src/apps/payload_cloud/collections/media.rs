use cargohold::{Collection, Upload, text};

pub fn media() -> Collection {
    Collection::new("media")
        .read_access(|_| true)
        .create_access(|_| true)
        .upload(Upload::new().mime_types(["image/*"]))
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
