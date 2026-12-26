use cargohold::{Collection, CollectionAdmin};

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .versions(false)
}
