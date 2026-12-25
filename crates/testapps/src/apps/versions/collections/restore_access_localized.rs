use cargohold::{
    AccessArgs, Collection, CollectionVersions,
    js::{Js, Prop},
    text,
};

pub fn restore_access_localized() -> Collection {
    Collection::new("restore-access-localized")
        .update_access(restore_access_localized_update_access)
        .field(text("title").localized().required())
        .versions(CollectionVersions::new().drafts(true))
}

fn restore_access_localized_update_access(args: AccessArgs) -> bool {
    if args.req.context.get("restoreAccessMode").is("allow") {
        return true;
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
