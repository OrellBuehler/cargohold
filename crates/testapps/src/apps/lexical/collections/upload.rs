use cargohold::{Collection, Field, Upload, field, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads")
        .field(text_field())
        .field(media())
        .upload(Upload::new().static_dir("collections/Upload/uploads"))
        .versions(false)
}

fn text_field() -> Field {
    text("text").into()
}

fn media() -> Field {
    upload("media", "uploads")
        .filter_options(field("mimeType").equals("image/png"))
        .into()
}

pub fn uploads2() -> Collection {
    Collection::new("uploads2")
        .field(text_field())
        .field(media())
        .field(text("altText"))
        .upload(Upload::new().static_dir("collections/Upload/uploads"))
        .versions(false)
}
