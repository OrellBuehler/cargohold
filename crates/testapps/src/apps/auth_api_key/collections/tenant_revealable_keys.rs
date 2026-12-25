use cargohold::{AccessArgs, ApiKeys, Auth, Collection, DocumentExt, text};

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

fn tenant_revealable_keys_update_access(args: AccessArgs) -> bool {
    let tenant = args.data.as_ref().and_then(|data| data.text("tenant"));
    args.user().is_some() && tenant == Some("match")
}
