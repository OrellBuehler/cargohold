use cargohold::{Document, Error, LoginHookArgs, Result};

// Not ported yet: hooks/collections/Users/afterLoginHook.ts:3
//
// async ({ req, user }) => {
//   return req.payload.update({
//     id: user.id,
//     collection: 'hooks-users',
//     data: {
//       afterLoginHook: true,
//     },
//     req,
//     overrideAccess: true,
//   })
// }
pub fn after_login_hook(_: LoginHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Users/afterLoginHook.ts:3",
    ))
}
