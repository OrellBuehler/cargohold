use cargohold::Collection;

pub fn users() -> Collection {
    Collection::new("users").auth(true).versions(false)
}
