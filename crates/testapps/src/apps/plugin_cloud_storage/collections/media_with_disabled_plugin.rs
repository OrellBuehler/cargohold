use cargohold::Collection;

pub fn media_with_disabled_plugin() -> Collection {
    Collection::new("media-with-disabled-plugin")
        .upload(true)
        .versions(false)
}
