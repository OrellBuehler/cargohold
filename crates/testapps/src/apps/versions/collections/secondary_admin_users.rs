use cargohold::{Collection, CollectionAdmin};

pub fn secondary_admin_users() -> Collection {
    Collection::new("secondary-admin-users")
        .admin_access(|_| true)
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
}
