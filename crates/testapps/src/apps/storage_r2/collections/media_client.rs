use cargohold::{Collection, Upload, text};

pub fn media_client() -> Collection {
    Collection::new("media-client")
        .upload(Upload::new().disable_local_storage(true))
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
