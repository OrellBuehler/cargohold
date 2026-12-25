use cargohold::{Collection, Upload, text};

pub fn documents() -> Collection {
    Collection::new("documents")
        .read_access(|_| true)
        .create_access(|_| true)
        .upload(Upload::new().static_dir("documents"))
        .field(text("title"))
        .versions(false)
}
