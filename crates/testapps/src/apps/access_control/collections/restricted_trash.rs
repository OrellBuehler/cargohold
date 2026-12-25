use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result, text,
};

pub fn restricted_trash() -> Collection {
    Collection::new("restricted-trash")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(restricted_trash_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: access-control/collections/RestrictedTrash/index.ts:14
//
// ({ req: { user } }) => {
//   // Allow delete access if the user has the 'dev@' email
//   return Boolean(user?.email?.includes('dev@'))
// }
fn restricted_trash_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "access-control/collections/RestrictedTrash/index.ts:14",
    ))
}
