use cargohold::{Access, AccessArgs, Error, Result};

// Not ported yet: src/access/adminOrPublishedStatus.ts:5
//
// ({ req: { user } }) => {
//   if (user && checkRole(['admin'], user)) {
//     return true
//   }
//
//   return {
//     _status: {
//       equals: 'published',
//     },
//   }
// }
pub fn admin_or_published_status(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "src/access/adminOrPublishedStatus.ts:5",
    ))
}
