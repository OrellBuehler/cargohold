use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result, text,
};

pub fn restricted_collection() -> Collection {
    Collection::new("restricted-collection")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(restricted_collection_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: trash/collections/RestrictedCollection/index.ts:11
//
// ({ req: { user } }) => {
//   // Allow delete access if the user has the 'is_admin' role
//   return Boolean(user?.roles?.includes('is_admin'))
// }
fn restricted_collection_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "trash/collections/RestrictedCollection/index.ts:11",
    ))
}
