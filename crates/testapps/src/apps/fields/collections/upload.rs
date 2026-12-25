use cargohold::{Collection, Upload, field, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads")
        .field(text("text"))
        .field(upload("media", "uploads").filter_options(field("mimeType").equals("image/png")))
        .upload(Upload::new().static_dir("collections/Upload/uploads"))
        .versions(false)
}
