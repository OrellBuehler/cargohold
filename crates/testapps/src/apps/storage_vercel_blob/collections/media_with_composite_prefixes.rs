use cargohold::{Collection, Upload};

pub fn media_with_composite_prefixes() -> Collection {
    Collection::new("media-with-composite-prefixes")
        .upload(
            Upload::new()
                .disable_local_storage(false)
                .filename_compound_index(["filename", "prefix"]),
        )
        .versions(false)
}
