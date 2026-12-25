use cargohold::{
    AdminConfig, Auth, Collection, Config, Error, RefreshHookArgs, RefreshResult, Result, json,
    select,
};

// Not ported yet: auth/removed-token/config.ts:12
//
// ({ args, user }) => {
//   args.req.responseHeaders ??= new Headers()
//   args.req.responseHeaders.append('Set-Cookie', providerCookie)
//
//   return {
//     exp: Math.floor(Date.now() / 1000) + 60,
//     refreshedToken: 'provider-access-token',
//     user,
//   }
// }
fn refresh_with_provider_cookie(_: RefreshHookArgs) -> Result<Option<RefreshResult>> {
    Err(Error::not_implemented("auth/removed-token/config.ts:12"))
}

fn users() -> Collection {
    Collection::new("users")
        .auth(Auth::new().remove_token_from_responses(true))
        .field(
            select("roles", ["admin", "editor", "moderator", "user", "viewer"])
                .read_access(|_| false)
                .default_value(json!(["user"]))
                .has_many(true)
                .label("Role")
                .required()
                .save_to_jwt(),
        )
        .refresh(refresh_with_provider_cookie)
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users())
        .debug(true)
}
