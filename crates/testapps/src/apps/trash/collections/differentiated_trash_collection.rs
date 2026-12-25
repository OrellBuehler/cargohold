use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result, text,
};

pub fn differentiated_trash_collection() -> Collection {
    Collection::new("differentiated-trash-collection")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(differentiated_trash_collection_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: trash/collections/DifferentiatedTrashCollection/index.ts:22
//
// ({ req: { user }, data }) => {
//   // Not logged in - no access
//   if (!user) {
//     return false
//   }
//
//   // Admins can do anything (trash or permanently delete)
//   if (user.roles?.includes('is_admin')) {
//     return true
//   }
//
//   // Regular users: check what operation they're attempting
//   // If data.deletedAt is being set, it's a trash attempt - allow it
//   if (data?.deletedAt) {
//     return true
//   }
//
//   // Otherwise it's a permanent delete attempt - deny for regular users
//   return false
// }
fn differentiated_trash_collection_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "trash/collections/DifferentiatedTrashCollection/index.ts:22",
    ))
}
