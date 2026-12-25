use cargohold::{
    Access, AccessArgs, Drafts, Global, GlobalAdmin, GlobalVersions, Where, document, field, text,
};

pub fn draft_unlimited_global() -> Global {
    Global::new("draft-unlimited-global")
        .label("Draft Unlimited Global")
        .admin(
            GlobalAdmin::new()
                .preview(|_| "https://payloadcms.com")
                .components(document! {
                    "views": {
                        "edit": {
                            "version": { "actions": ["/elements/GlobalVersionButton/index.js"] },
                            "versions": { "actions": ["/elements/GlobalVersionsButton/index.js"] },
                        },
                    },
                }),
        )
        .versions(
            GlobalVersions::new()
                .max(0)
                .drafts(Drafts::new().schedule_publish(true)),
        )
        .read_access(draft_unlimited_global_read_access)
        .field(text("title").required().localized())
}

fn draft_unlimited_global_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}
