use cargohold::{Access, AccessArgs, Error, Result};

// Not ported yet: src/access/adminOnly.ts:5
//
// ({ req: { user } }) => {
//   if (user) return checkRole(['admin'], user)
//
//   return false
// }
pub fn admin_only(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("src/access/adminOnly.ts:5"))
}
