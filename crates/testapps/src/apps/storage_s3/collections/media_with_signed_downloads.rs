use cargohold::Collection;

pub fn media_with_signed_downloads() -> Collection {
    Collection::new("media-with-signed-downloads")
        .upload(true)
        .versions(false)
}
