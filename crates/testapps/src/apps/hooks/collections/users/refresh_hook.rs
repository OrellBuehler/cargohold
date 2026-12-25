use cargohold::{RefreshHookArgs, RefreshResult, User};

pub fn refresh_hook(args: RefreshHookArgs) -> Option<RefreshResult> {
    if args.user.get("email")? != "dontrefresh@payloadcms.com" {
        return None;
    }
    Some(RefreshResult {
        exp: 1,
        refreshed_token: "fake".into(),
        user: User::from(args.user),
        ..RefreshResult::default()
    })
}
