use cargohold::{
    AdminConfig, Auth, AuthStrategy, AuthStrategyArgs, AuthStrategyResult, Collection, Config,
    Error, Function, Result, TypescriptConfig, json, select, text,
};

// Not ported yet: auth/custom-strategy/config.ts:12
//
// async ({ headers, payload }) => {
//   const usersQuery = await payload.find({
//     collection: usersSlug,
//     where: {
//       code: {
//         equals: headers.get('code'),
//       },
//       secret: {
//         equals: headers.get('secret'),
//       },
//     },
//     overrideAccess: true,
//   })
//
//   const user = usersQuery.docs[0] || null
//   if (!user) {
//     return { user: null }
//   }
//
//   return {
//     responseHeaders: new Headers({
//       'Smile-For-Me': 'please',
//     }),
//     user: {
//       ...user,
//       collection: usersSlug,
//     },
//   }
// }
fn custom_authentication_strategy(_: AuthStrategyArgs) -> Result<AuthStrategyResult> {
    Err(Error::not_implemented("auth/custom-strategy/config.ts:12"))
}

fn users() -> Collection {
    Collection::new("users")
        .create_access(|_| true)
        .auth(
            Auth::new()
                .disable_local_strategy(true)
                .strategies([AuthStrategy {
                    name: "test-local".into(),
                    authenticate: Function::new(custom_authentication_strategy),
                }]),
        )
        .field(text("code").index().label("Code").unique())
        .field(text("secret").label("Secret"))
        .field(text("name").label("Name"))
        .field(
            select("roles", ["admin", "editor", "moderator", "user", "viewer"])
                .default_value(json!(["user"]))
                .has_many(true)
                .label("Role")
                .required()
                .save_to_jwt(),
        )
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(users())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
