use cargohold::{AccessArgs, Auth, Collection, FieldAccessArgs, Req, text};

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

fn restricted_api_keys_update_access(args: AccessArgs) -> bool {
    is_allowed(&args.req, "canUpdateAPIKeys")
}

fn api_key_create_access(args: FieldAccessArgs) -> bool {
    is_allowed(&args.req, "canManageAPIKeys")
}

fn api_key_update_access(args: FieldAccessArgs) -> bool {
    is_allowed(&args.req, "canManageAPIKeys")
}

fn is_allowed(req: &Req, name: &str) -> bool {
    let user = req.user.as_ref();
    let user = user.filter(|user| user.collection() == "admin-users");
    user.is_some_and(|user| user.get(name) == Some(&true.into()))
}
