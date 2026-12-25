use cargohold::{AdminAccessArgs, Error, Result};

// Not ported yet: v4/collections/Users/index.ts:12
//
// ({ req: { user } }) => {
//   return Boolean(user && 'roles' in user && user.roles?.includes('admin'))
// }
pub fn users_admin_access(_: AdminAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("v4/collections/Users/index.ts:12"))
}
