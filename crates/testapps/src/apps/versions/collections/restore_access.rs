use cargohold::{
    Access, AccessArgs, Collection, CollectionVersions, field,
    js::{Js, Prop},
    text,
};

pub fn restore_access() -> Collection {
    Collection::new("restore-access")
        .read_versions_access(restore_access_read_versions_access)
        .update_access(restore_access_update_access)
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(true))
}

fn restore_access_read_versions_access(args: AccessArgs) -> Access {
    if args.req.context.get("readVersionsMode").is("deny") {
        return Access::Deny;
    }
    if args.req.context.get("readVersionsMode").is("constrained") {
        return Access::Where(field("version.title").equals("__no_version_matches__"));
    }
    Access::Allow
}

fn restore_access_update_access(args: AccessArgs) -> bool {
    if args.req.context.get("restoreAccessMode").is("allow") {
        return true;
    }
    if args.req.context.get("restoreAccessMode").is("deny") {
        return false;
    }
    if args.req.context.get("restoreAccessMode").is("publishGate") {
        return !args.data.prop("_status").is("published");
    }
    if args
        .req
        .context
        .get("restoreAccessMode")
        .is("unpublishGate")
    {
        return !args.data.prop("_status").is("draft");
    }
    true
}
