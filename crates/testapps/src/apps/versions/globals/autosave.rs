use cargohold::{Access, AccessArgs, Drafts, Global, GlobalVersions, Where, field, text};

pub fn autosave_global() -> Global {
    Global::new("autosave-global")
        .read_access(autosave_global_read_access)
        .field(text("title").localized().required())
        .label("Autosave Global")
        .versions(
            GlobalVersions::new()
                .drafts(Drafts::new().autosave(true))
                .max(20),
        )
}

fn autosave_global_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}
