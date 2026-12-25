use cargohold::{
    Access, AccessArgs, Global, GlobalAdmin, GlobalVersions, Where, document, field, text,
};

pub fn draft_with_max_global() -> Global {
    Global::new("draft-with-max-global")
        .label("Draft with Max Global")
        .admin(GlobalAdmin::new().components(document! {
            "views": {
                "edit": {
                    "version": { "actions": ["/elements/GlobalVersionButton/index.js"] },
                    "versions": { "actions": ["/elements/GlobalVersionsButton/index.js"] },
                },
            },
        }))
        .versions(GlobalVersions::new().max(1).drafts(true))
        .read_access(draft_with_max_global_read_access)
        .field(text("title").required().localized())
}

fn draft_with_max_global_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}
