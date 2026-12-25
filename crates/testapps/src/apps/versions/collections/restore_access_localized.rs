use cargohold::{Access, AccessArgs, Collection, CollectionVersions, Error, Result, text};

pub fn restore_access_localized() -> Collection {
    Collection::new("restore-access-localized")
        .update_access(restore_access_localized_update_access)
        .field(text("title").localized().required())
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: versions/collections/RestoreAccessLocalized.ts:15
//
// ({ data, req: { context } }) => {
//   if (context?.restoreAccessMode === 'allow') {
//     return true
//   }
//
//   // Unpublish gate: a non-publisher may not take any locale offline.
//   if (context?.restoreAccessMode === 'unpublishGate') {
//     return data?._status !== 'draft'
//   }
//
//   return true
// }
fn restore_access_localized_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/RestoreAccessLocalized.ts:15",
    ))
}
