use cargohold::{Auth, Collection, CollectionAdmin};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(Auth::new().max_login_attempts(2))
        .admin(CollectionAdmin::new().use_as_title("email"))
        .versions(false)
}
