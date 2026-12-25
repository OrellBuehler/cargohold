use cargohold::{Error, FieldAccessArgs, Result};

// Not ported yet: src/access/adminOnlyFieldAccess.ts:5
//
// ({ req: { user } }) => {
//   if (user) return checkRole(['admin'], user)
//
//   return false
// }
pub fn admin_only_field_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "src/access/adminOnlyFieldAccess.ts:5",
    ))
}
