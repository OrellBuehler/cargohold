use cargohold::{
    Access, AccessArgs, Auth, Collection, Error, FieldAccessArgs, Result, json, select, text,
};

pub fn auth() -> Collection {
    Collection::new("auth-collection")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(auth_collection_update_access)
        .auth(Auth::new().verify(true))
        .disable_duplicate(false)
        .field(text("email").update_access(email_update_access))
        .field(
            text("password")
                .update_access(password_update_access)
                .hidden(),
        )
        .field(
            select("roles", ["admin", "user"])
                .create_access(roles_create_access)
                .read_access(roles_read_access)
                .update_access(roles_update_access)
                .default_value(json!(["user"]))
                .has_many(true),
        )
        .versions(false)
}

// Not ported yet: access-control/collections/Auth/index.ts:10
//
// ({ id, req: { user } }) =>
// user?.collection === usersSlug || (user?.collection === authSlug && user?.id === id)
fn auth_collection_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:10",
    ))
}

// Not ported yet: access-control/collections/Auth/index.ts:26
//
// ({ data, req: { user } }) => {
//   const isUserOrSelf =
//     (user && 'roles' in user && user?.roles?.includes('admin')) ||
//     (user?.id === data?.id && user?.collection === 'auth-collection')
//   return isUserOrSelf
// }
fn email_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:26",
    ))
}

// Not ported yet: access-control/collections/Auth/index.ts:45
//
// ({ id, req: { user } }) => {
//   const isUserOrSelf =
//     (user && 'roles' in user && user?.roles?.includes('admin')) ||
//     (user?.collection === authSlug && user?.id === id)
//   return isUserOrSelf
// }
fn password_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:45",
    ))
}

// Not ported yet: access-control/collections/Auth/index.ts:58
//
// ({ req }) =>
// Boolean(req.user?.collection === 'users' && req.user.roles?.includes('admin'))
fn roles_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:58",
    ))
}

// Not ported yet: access-control/collections/Auth/index.ts:60
//
// ({ req }) =>
// Boolean(req.user?.collection === 'users' && req.user.roles?.includes('admin'))
fn roles_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:60",
    ))
}

// Not ported yet: access-control/collections/Auth/index.ts:62
//
// ({ req }) =>
// Boolean(req.user?.collection === 'users' && req.user.roles?.includes('admin'))
fn roles_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/Auth/index.ts:62",
    ))
}
