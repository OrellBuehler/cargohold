use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions,
    js::{Js, Prop},
    text,
};

pub fn restricted_collection() -> Collection {
    Collection::new("restricted-collection")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(|args: AccessArgs| args.req.user.prop("roles").includes("is_admin"))
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}
