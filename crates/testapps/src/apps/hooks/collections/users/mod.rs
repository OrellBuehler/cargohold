pub mod after_login_hook;
pub mod me_hook;
pub mod refresh_hook;

use cargohold::{
    BeforeValidateArgs, Collection, Document, Error, LoginHookArgs, Result, checkbox, json, select,
};

// Not ported yet: hooks/collections/Users/index.ts:10
//
// ({ req, user }) => {
//   const isAdmin = user.roles.includes('admin') ? user : undefined
//   if (!isAdmin) {
//     throw new AuthenticationError(req.t)
//   }
//   return user
// }
fn before_login_hook(_: LoginHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Users/index.ts:10",
    ))
}

pub fn users() -> Collection {
    Collection::new("hooks-users")
        .auth(true)
        .field(
            select("roles", ["admin", "user"])
                .default_value(json!(["user"]))
                .has_many(true)
                .label("Role")
                .required()
                .save_to_jwt(),
        )
        .field(checkbox("afterLoginHook"))
        .before_validate(hooks_users_before_validate)
        .me(me_hook::me_hook)
        .refresh(refresh_hook::refresh_hook)
        .after_login(after_login_hook::after_login_hook)
        .before_login(before_login_hook)
        .versions(false)
}

// Not ported yet: hooks/collections/Users/index.ts:53
//
// ({ context, draft }) => {
//   if (Array.isArray(context.resetPasswordDraftCalls)) {
//     context.resetPasswordDraftCalls.push(draft)
//   }
// }
fn hooks_users_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/Users/index.ts:53",
    ))
}
