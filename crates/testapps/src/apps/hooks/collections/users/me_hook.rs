use cargohold::{MeHookArgs, MeResult, User};

pub fn me_hook(args: MeHookArgs) -> Option<MeResult> {
    if args.user.get("email")? != "dontrefresh@payloadcms.com" {
        return None;
    }
    Some(MeResult {
        exp: Some(10000),
        user: Some(User::from(args.user)),
        ..MeResult::default()
    })
}
