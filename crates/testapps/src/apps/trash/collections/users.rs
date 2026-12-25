use cargohold::{Collection, CollectionAdmin, select, text};

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .trash(true)
        .auth(true)
        .field(text("name"))
        .field(select("roles", [("is_user", "User"), ("is_admin", "Admin")]).has_many(true))
        .versions(false)
}
