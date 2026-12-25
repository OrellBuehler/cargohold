use cargohold::{Collection, Upload, text};

pub fn media_with_direct_access() -> Collection {
    Collection::new("media-with-direct-access")
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .admin_thumbnail("thumbnail"),
        )
        .field(text("alt").label("Alt Text"))
        .versions(false)
}
