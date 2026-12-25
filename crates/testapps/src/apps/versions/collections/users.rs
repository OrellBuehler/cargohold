use cargohold::{Collection, CollectionAdmin};

pub fn users() -> Collection {
    Collection::new("users")
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
}
