use cargohold::{Collection, Upload, text};

pub fn documents() -> Collection {
    Collection::new("documents")
        .upload(Upload::new().static_dir("collections/uploads-documents"))
        .field(text("alt"))
        .versions(false)
}
