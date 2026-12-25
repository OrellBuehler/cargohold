use cargohold::{
    AdminAccessArgs, Collection, CollectionAdmin, email,
    js::{Js, Prop},
};

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(|args: AdminAccessArgs| {
            !args.req.user.prop("email").is("non-admin@example.com")
        })
        .read_access(|_| true)
        .admin(CollectionAdmin::new().use_as_title("email"))
        .auth(true)
        .field(email("email").label("Custom Email"))
        .versions(false)
}
