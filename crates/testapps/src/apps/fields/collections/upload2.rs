use cargohold::{Collection, Labels, Upload, text, upload};

pub fn uploads2() -> Collection {
    Collection::new("uploads2")
        .upload(Upload::new().static_dir("collections/Upload2/uploads2"))
        .labels(Labels::new("Upload 2", "Uploads 2"))
        .field(text("text"))
        .field(upload("media", "uploads2"))
        .versions(false)
}
