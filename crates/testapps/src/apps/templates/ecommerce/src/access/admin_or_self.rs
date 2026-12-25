use cargohold::{Access, AccessArgs, Error, Result};

// Not ported yet: src/access/adminOrSelf.ts:10
//
// ({ req: { user } }) => {
//   if (user) {
//     if (checkRole(['admin'], user)) {
//       return true
//     }
//
//     return {
//       id: {
//         equals: user.id,
//       },
//     }
//   }
//
//   return false
// }
pub fn admin_or_self(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("src/access/adminOrSelf.ts:10"))
}
