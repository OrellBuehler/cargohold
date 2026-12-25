use cargohold::{Auth, Collection, CollectionAdmin};

pub fn users_collection() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(Auth::new().use_api_key(true))
}
