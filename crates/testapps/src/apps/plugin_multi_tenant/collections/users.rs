use cargohold::{Collection, CollectionAdmin, select};

pub fn users() -> Collection {
    Collection::new("users")
        .auth(true)
        .admin(
            CollectionAdmin::new()
                .use_as_title("email")
                .group("Administrative"),
        )
        .read_access(|_| true)
        .field(
            select("roles", [("admin", "Admin"), ("user", "User")])
                .has_many(true)
                .save_to_jwt(),
        )
        .versions(false)
}
