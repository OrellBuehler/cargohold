use cargohold::{Auth, Collection, CollectionAdmin};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(Auth::new().use_api_key(true))
        .admin(CollectionAdmin::new().use_as_title("email"))
        .versions(false)
}
