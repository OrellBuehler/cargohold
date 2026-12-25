use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions,
    js::{Js, Prop},
    text,
};

pub fn differentiated_trash_collection() -> Collection {
    Collection::new("differentiated-trash-collection")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(differentiated_trash_collection_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn differentiated_trash_collection_delete_access(args: AccessArgs) -> bool {
    if args.req.user.is_none() {
        return false;
    }
    if args.req.user.prop("roles").includes("is_admin") {
        return true;
    }
    if args.data.prop("deletedAt").is_truthy() {
        return true;
    }
    false
}
