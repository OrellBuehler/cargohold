use cargohold::{Access, AccessArgs, Collection, CollectionVersions, Error, Result, text};

pub fn restore_access() -> Collection {
    Collection::new("restore-access")
        .read_versions_access(restore_access_read_versions_access)
        .update_access(restore_access_update_access)
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: versions/collections/RestoreAccess.ts:14
//
// ({ req: { context } }) => {
//   if (context?.readVersionsMode === 'deny') {
//     return false
//   }
//
//   if (context?.readVersionsMode === 'constrained') {
//     // Intentionally matches no version so restore must surface Forbidden.
//     return { 'version.title': { equals: '__no_version_matches__' } }
//   }
//
//   return true
// }
fn restore_access_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/RestoreAccess.ts:14",
    ))
}

// Not ported yet: versions/collections/RestoreAccess.ts:26
//
// ({ data, req: { context } }) => {
//   if (context?.restoreAccessMode === 'allow') {
//     return true
//   }
//
//   if (context?.restoreAccessMode === 'deny') {
//     return false
//   }
//
//   // Publish gate: a non-publisher may not set the document to published.
//   if (context?.restoreAccessMode === 'publishGate') {
//     return data?._status !== 'published'
//   }
//
//   // Unpublish gate: a non-publisher may not set the document to draft.
//   if (context?.restoreAccessMode === 'unpublishGate') {
//     return data?._status !== 'draft'
//   }
//
//   return true
// }
fn restore_access_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/RestoreAccess.ts:26",
    ))
}
