use cargohold::{AdminAccessArgs, Collection, CollectionAdmin, Error, Result, email};

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(users_admin_access)
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(email("email").label("Custom Email"))
        .versions(false)
}

// Not ported yet: plugin-seo/collections/Users.ts:6
//
// ({ req }) => req.user?.email !== 'non-admin@example.com'
fn users_admin_access(_: AdminAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("plugin-seo/collections/Users.ts:6"))
}
