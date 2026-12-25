use cargohold::{Collection, Upload, field, rich_text, upload};

pub fn media() -> Collection {
    Collection::new("media")
        .upload(Upload::new().static_dir("media"))
        .field(upload("media", "media").filter_options(field("mimeType").equals("image/png")))
        .field(rich_text("richText"))
        .versions(false)
}
