use cargohold::{Access, AccessArgs, Auth, Collection, Error, FieldAccessArgs, Result, text};

pub fn restricted_api_keys() -> Collection {
    Collection::new("restricted-api-keys")
        .update_access(restricted_api_keys_update_access)
        .auth(Auth::new().disable_local_strategy(true).use_api_key(true))
        .field(
            text("apiKey")
                .create_access(api_key_create_access)
                .update_access(api_key_update_access),
        )
}

// Not ported yet: auth/api-key/collections/RestrictedAPIKeys.ts:8
//
// ({ req }) =>
// req.user?.collection === adminUsersSlug && req.user.canUpdateAPIKeys === true
fn restricted_api_keys_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "auth/api-key/collections/RestrictedAPIKeys.ts:8",
    ))
}

// Not ported yet: auth/api-key/collections/RestrictedAPIKeys.ts:20
//
// ({ req }) =>
// req.user?.collection === adminUsersSlug && req.user.canManageAPIKeys === true
fn api_key_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "auth/api-key/collections/RestrictedAPIKeys.ts:20",
    ))
}

// Not ported yet: auth/api-key/collections/RestrictedAPIKeys.ts:22
//
// ({ req }) =>
// req.user?.collection === adminUsersSlug && req.user.canManageAPIKeys === true
fn api_key_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "auth/api-key/collections/RestrictedAPIKeys.ts:22",
    ))
}
