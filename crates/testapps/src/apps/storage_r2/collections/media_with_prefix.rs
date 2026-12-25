use cargohold::Collection;

pub fn media_with_prefix() -> Collection {
    Collection::new("media-with-prefix")
        .upload(true)
        .versions(false)
}
