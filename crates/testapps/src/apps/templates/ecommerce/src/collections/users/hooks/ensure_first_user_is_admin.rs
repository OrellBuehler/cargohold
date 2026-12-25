use cargohold::{Error, FieldHookArgs, FieldHookOutput, Result};

// Not ported yet: src/collections/Users/hooks/ensureFirstUserIsAdmin.ts:10
//
// async ({ operation, req, value }) => {
//   if (operation === 'create') {
//     const users = await req.payload.find({
//       collection: 'users',
//       depth: 0,
//       limit: 0,
//       overrideAccess: true,
//     })
//     if (users.totalDocs === 0) {
//       // if `admin` not in array of values, add it
//       if (!(value || []).includes('admin')) {
//         return [...(value || []), 'admin']
//       }
//     }
//   }
//
//   return value
// }
pub fn ensure_first_user_is_admin(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "src/collections/Users/hooks/ensureFirstUserIsAdmin.ts:10",
    ))
}
