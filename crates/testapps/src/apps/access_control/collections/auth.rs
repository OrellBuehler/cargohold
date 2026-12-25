use cargohold::{
    AccessArgs, Auth, Collection, DocumentExt, FieldAccessArgs, User, json, select, text,
};

pub fn auth() -> Collection {
    Collection::new("auth-collection")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(auth_collection_update_access)
        .auth(Auth::new().verify(true))
        .disable_duplicate(false)
        .field(text("email").update_access(email_update_access))
        .field(
            text("password")
                .update_access(password_update_access)
                .hidden(),
        )
        .field(
            select("roles", ["admin", "user"])
                .create_access(roles_create_access)
                .read_access(roles_read_access)
                .update_access(roles_update_access)
                .default_value(json!(["user"]))
                .has_many(true),
        )
        .versions(false)
}

fn auth_collection_update_access(args: AccessArgs) -> bool {
    args.user().is_some_and(|user| {
        let is_self = user.collection() == "auth-collection" && user.id() == args.id;
        user.collection() == "users" || is_self
    })
}

fn email_update_access(args: FieldAccessArgs) -> bool {
    let user = args.req.user.as_ref();
    let id = args.data.and_then(|data| data.id());
    is_admin(user) || user.is_some_and(|user| is_from_here(user) && user.id() == id)
}

fn password_update_access(args: FieldAccessArgs) -> bool {
    let user = args.req.user.as_ref();
    is_admin(user) || user.is_some_and(|user| is_from_here(user) && user.id() == args.id)
}

fn roles_create_access(args: FieldAccessArgs) -> bool {
    is_admin_user(&args)
}

fn roles_read_access(args: FieldAccessArgs) -> bool {
    is_admin_user(&args)
}

fn roles_update_access(args: FieldAccessArgs) -> bool {
    is_admin_user(&args)
}

fn is_from_here(user: &User) -> bool {
    user.collection() == "auth-collection"
}

fn is_admin(user: Option<&User>) -> bool {
    let roles = user.and_then(|user| user.get("roles")?.as_array());
    roles.is_some_and(|roles| roles.iter().any(|role| role == "admin"))
}

fn is_admin_user(args: &FieldAccessArgs) -> bool {
    let user = args.req.user.as_ref();
    is_admin(user) && user.is_some_and(|user| user.collection() == "users")
}
