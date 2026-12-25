use cargohold::{Collection, CollectionAdmin};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .read_access(|_| true)
        .versions(false)
}
