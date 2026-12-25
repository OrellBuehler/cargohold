use cargohold::{Collection, Upload, text};

pub fn media_with_prefix() -> Collection {
    Collection::new("media-with-prefix")
        .upload(
            Upload::new()
                .disable_local_storage(false)
                .filename_compound_index(["filename", "prefix"]),
        )
        .field(text("prefix"))
        .versions(false)
}
