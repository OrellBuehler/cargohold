use cargohold::{Collection, CollectionAdmin, select};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .read_access(|_| true)
        .field(select("roles", [("admin", "Admin")]).has_many(true))
        .versions(false)
}
