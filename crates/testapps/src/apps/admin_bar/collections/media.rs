use cargohold::Collection;

pub fn media_collection() -> Collection {
    Collection::new("media")
        .create_access(|_| true)
        .read_access(|_| true)
        .upload(true)
        .versions(false)
}
