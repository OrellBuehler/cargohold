use cargohold::Collection;

pub fn media() -> Collection {
    Collection::new("media")
        .upload(true)
        .read_access(|_| true)
        .versions(false)
}
