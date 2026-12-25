use cargohold::{Access, AccessArgs, ApiKeys, Auth, Collection, Error, Result, text};

pub fn tenant_revealable_keys() -> Collection {
    Collection::new("tenantRevealableKeys")
        .read_access(|_| true)
        .update_access(tenant_revealable_keys_update_access)
        .auth(
            Auth::new()
                .disable_local_strategy(true)
                .use_api_key(ApiKeys { reveal: true }),
        )
        .field(text("tenant"))
}

// Not ported yet: auth-api-key/collections/TenantRevealableKeys.ts:11
//
// ({ req, data }) => Boolean(req.user) && data?.tenant === 'match'
fn tenant_revealable_keys_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "auth-api-key/collections/TenantRevealableKeys.ts:11",
    ))
}
