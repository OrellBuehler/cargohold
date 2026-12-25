use cargohold::{
    Access, AccessArgs, ApiKeys, Auth, Collection, CollectionVersions, Error, FieldAccessArgs,
    FieldAdmin, Result, checkbox, text,
};

pub fn restricted_revealable_keys() -> Collection {
    Collection::new("restrictedRevealableKeys")
        .read_access(restricted_revealable_keys_read_access)
        .update_access(restricted_revealable_keys_update_access)
        .auth(
            Auth::new()
                .disable_local_strategy(true)
                .use_api_key(ApiKeys { reveal: true }),
        )
        .field(text("apiKey").update_access(api_key_update_access))
        .field(checkbox("denyCollectionReadAccess").admin(FieldAdmin::new().hidden(true)))
        .field(checkbox("denyAPIKeyUpdateAccess").admin(FieldAdmin::new().hidden(true)))
        .field(checkbox("denyCollectionUpdateAccess").admin(FieldAdmin::new().hidden(true)))
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: auth-api-key/collections/RestrictedRevealableKeys.ts:8
//
// ({ req }) => (req.user ? { denyCollectionReadAccess: { not_equals: true } } : false)
fn restricted_revealable_keys_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "auth-api-key/collections/RestrictedRevealableKeys.ts:8",
    ))
}

// Not ported yet: auth-api-key/collections/RestrictedRevealableKeys.ts:9
//
// ({ req }) => (req.user ? { denyCollectionUpdateAccess: { not_equals: true } } : false)
fn restricted_revealable_keys_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "auth-api-key/collections/RestrictedRevealableKeys.ts:9",
    ))
}

// Not ported yet: auth-api-key/collections/RestrictedRevealableKeys.ts:20
//
// ({ doc }) =>
// doc?.denyAPIKeyUpdateAccess !== true && typeof doc?.apiKey === 'undefined'
fn api_key_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "auth-api-key/collections/RestrictedRevealableKeys.ts:20",
    ))
}
