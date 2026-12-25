use cargohold::{Error, MeHookArgs, MeResult, Result};

// Not ported yet: hooks/collections/Users/meHook.ts:3
//
// ({ user }) => {
//   if (user.email === 'dontrefresh@payloadcms.com') {
//     return {
//       exp: 10000,
//       user,
//     }
//   }
// }
pub fn me_hook(_: MeHookArgs) -> Result<Option<MeResult>> {
    Err(Error::not_implemented(
        "hooks/collections/Users/meHook.ts:3",
    ))
}
