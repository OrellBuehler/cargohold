use cargohold::{Collection, Upload, text};

pub fn media_with_overwrite() -> Collection {
    Collection::new("media-with-overwrite")
        .upload(Upload::new().disable_local_storage(true))
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
