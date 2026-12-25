use cargohold::{
    AdminConfig, Auth, AuthStrategy, AuthStrategyArgs, AuthStrategyResult, Collection, Config,
    Find, Function, LocalApi, Result, TypescriptConfig, User, field, json, select, text,
};
use http::{HeaderMap, HeaderValue};

async fn custom_authentication_strategy(args: AuthStrategyArgs) -> Result<AuthStrategyResult> {
    let header = |name| args.headers.get(name).and_then(|value| value.to_str().ok());
    let filter = field("code").equals(header("code"));
    let find = Find::new("users")
        .filter(filter.and(field("secret").equals(header("secret"))))
        .override_access(true);
    let users = args.req.cms.find(find).await?;
    let Some(user) = users.docs.into_iter().next() else {
        return Ok(AuthStrategyResult::default());
    };
    let mut headers = HeaderMap::new();
    headers.insert("smile-for-me", HeaderValue::from_static("please"));
    Ok(AuthStrategyResult {
        user: Some(User::new("users", user)),
        response_headers: Some(headers),
    })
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
