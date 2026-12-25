use cargohold::{Collection, Upload, text};

pub fn restricted_media() -> Collection {
    Collection::new("restricted-media")
        .upload(
            Upload::new()
                .mime_types(["image/png"])
                .disable_local_storage(true),
        )
        .field(text("title"))
        .versions(false)
}
