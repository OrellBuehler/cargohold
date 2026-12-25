use cargohold::{AdminAccessArgs, Collection, CollectionAdmin, Error, Result, json, select, text};

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(users_admin_access)
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(text("name"))
        .field(
            select("roles", [("admin", "Admin"), ("user", "User")])
                .default_value(json!(["user"]))
                .has_many(true),
        )
        .versions(false)
}

// Not ported yet: plugin-stripe/collections/Users.ts:6
//
// ({ req: { user } }) => Boolean(user && 'roles' in user && user.roles?.includes('admin'))
fn users_admin_access(_: AdminAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "plugin-stripe/collections/Users.ts:6",
    ))
}
