use cargohold::{Access, AccessArgs, Error, Global, GlobalVersions, Result, text};

// Not ported yet: versions/globals/RestoreAccess.ts:8
//
// ({ req: { context } }) => {
//   if (context?.readVersionsMode === 'constrained') {
//     // Intentionally matches no version so restore must surface Forbidden.
//     return { 'version.title': { equals: '__no_version_matches__' } }
//   }
//
//   return true
// }
pub fn restore_access_global_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/globals/RestoreAccess.ts:8",
    ))
}

// Not ported yet: versions/globals/RestoreAccess.ts:16
//
// ({ data, req: { context } }) => {
//   switch (context?.restoreAccessMode) {
//     case 'allow':
//       return true
//     case 'deny':
//       return false
//     case 'idConstraint':
//       return { id: { equals: context.restoreAccessGlobalID } }
//     case 'publishGate':
//       // Publish gate: a non-publisher may not set the global to published.
//       return data?._status !== 'published'
//     case 'unpublishGate':
//       // Unpublish gate: a non-publisher may not set the global to draft.
//       return data?._status !== 'draft'
//     default:
//       // Constrained: only allow when the current global is unlocked.
//       // Uses `equals` because it filters consistently across all database
//       // adapters (relational `not_equals` has NULL/text semantics that differ
//       // from MongoDB).
//       return { title: { equals: 'unlocked' } }
//   }
// }
pub fn restore_access_global_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/globals/RestoreAccess.ts:16",
    ))
}

pub fn restore_access_global() -> Global {
    Global::new("restore-access-global")
        .read_versions_access(restore_access_global_read_versions_access)
        .update_access(restore_access_global_update_access)
        .field(text("title").required())
        .versions(GlobalVersions::new().drafts(true))
}
