use std::time::{SystemTime, UNIX_EPOCH};

use cargohold::{
    AdminConfig, Auth, Collection, Config, RefreshHookArgs, RefreshResult, Result, json, select,
};
use http::{HeaderValue, header::SET_COOKIE};

fn refresh_with_provider_cookie(args: RefreshHookArgs) -> Result<Option<RefreshResult>> {
    let cookie = HeaderValue::from_static("provider-access-token=refreshed; HttpOnly; Path=/");
    let headers = &args.req.response_headers;
    headers.update(|headers| {
        headers.append(SET_COOKIE, cookie);
    });
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    Ok(Some(RefreshResult {
        exp: i64::try_from(now)? + 60,
        refreshed_token: "provider-access-token".into(),
        user: args.user.into(),
        ..RefreshResult::default()
    }))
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
