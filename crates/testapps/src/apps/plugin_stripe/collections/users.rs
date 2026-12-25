use cargohold::{
    AdminAccessArgs, Collection, CollectionAdmin,
    js::{Js, Prop},
    json, select, text,
};

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(|args: AdminAccessArgs| {
            args.req.user.is_some()
                && args.req.user.has("roles")
                && args.req.user.prop("roles").includes("admin")
        })
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(text("name"))
        .field(
            select("roles", [("admin", "Admin"), ("user", "User")])
                .default_value(json!(["user"]))
                .has_many(true),
        )
        .versions(false)
}
