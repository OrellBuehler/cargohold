use cargohold::{Error, RefreshHookArgs, RefreshResult, Result};

// Not ported yet: hooks/collections/Users/refreshHook.ts:3
//
// ({ user }) => {
//   if (user.email === 'dontrefresh@payloadcms.com') {
//     return {
//       exp: 1,
//       refreshedToken: 'fake',
//       user,
//     }
//   }
// }
pub fn refresh_hook(_: RefreshHookArgs) -> Result<Option<RefreshResult>> {
    Err(Error::not_implemented(
        "hooks/collections/Users/refreshHook.ts:3",
    ))
}
