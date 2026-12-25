pub mod after_login_hook;
pub mod me_hook;
pub mod refresh_hook;

use cargohold::{
    BeforeValidateArgs, Collection, Document, Error, LoginHookArgs, Result, Value, checkbox, json,
    select,
};

fn before_login_hook(args: LoginHookArgs) -> Result<Document> {
    let roles = args.user.get("roles").and_then(Value::as_array);
    if !roles.is_some_and(|roles| roles.contains(&"admin".into())) {
        return Err(Error::authentication(&args.req.i18n, false));
    }
    Ok(args.user)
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

fn hooks_users_before_validate(args: BeforeValidateArgs) {
    let context = &args.req.context;
    if let Some(Value::Array(mut calls)) = context.get("resetPasswordDraftCalls") {
        calls.push(args.draft.into());
        context.set("resetPasswordDraftCalls", calls);
    }
}
