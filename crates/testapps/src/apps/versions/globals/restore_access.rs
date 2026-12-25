use cargohold::{
    Access, AccessArgs, Global, GlobalVersions, field,
    js::{Js, Prop},
    text,
};

pub fn restore_access_global_read_versions_access(args: AccessArgs) -> Access {
    if args.req.context.get("readVersionsMode").is("constrained") {
        return Access::Where(field("version.title").equals("__no_version_matches__"));
    }
    Access::Allow
}

pub fn restore_access_global_update_access(args: AccessArgs) -> Access {
    let context = &args.req.context;
    let status = args.data.prop("_status");
    let mode = context.get("restoreAccessMode");
    match mode.as_text().as_deref().unwrap_or_default() {
        "allow" => Access::Allow,
        "deny" => Access::Deny,
        "idConstraint" => Access::Where(field("id").equals(context.get("restoreAccessGlobalID"))),
        "publishGate" => (!status.is("published")).into(),
        "unpublishGate" => (!status.is("draft")).into(),
        _ => Access::Where(field("title").equals("unlocked")),
    }
}

pub fn restore_access_global() -> Global {
    Global::new("restore-access-global")
        .read_versions_access(restore_access_global_read_versions_access)
        .update_access(restore_access_global_update_access)
        .field(text("title").required())
        .versions(GlobalVersions::new().drafts(true))
}
