use cargohold::{
    AccessArgs, Collection, CollectionAdmin,
    js::{Js, Prop},
    select, text,
};

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .auth(true)
        .read_access(|args: AccessArgs| {
            args.req.user.prop("roles").includes("is_admin")
                || args.req.user.prop("id").is(&args.id)
        })
        .field(text("name"))
        .field(select("roles", [("is_user", "User"), ("is_admin", "Admin")]).has_many(true))
        .versions(false)
}
