use cargohold::{Access, AccessArgs, Collection, CollectionAdmin, Error, Result, select, text};

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .auth(true)
        .read_access(users_read_access)
        .field(text("name"))
        .field(select("roles", [("is_user", "User"), ("is_admin", "Admin")]).has_many(true))
        .versions(false)
}

// Not ported yet: locked-documents/collections/Users/index.ts:12
//
// ({ req: { user }, id }) => {
//   // Allow access if the user has the 'is_admin' role or if they are reading their own record
//   return Boolean(user?.roles?.includes('is_admin') || user?.id === id)
// }
fn users_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "locked-documents/collections/Users/index.ts:12",
    ))
}
