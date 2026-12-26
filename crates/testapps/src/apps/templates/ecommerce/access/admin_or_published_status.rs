use cargohold::{
    Access, AccessArgs, field,
    js::{Js, Prop},
};

pub fn admin_or_published_status(args: AccessArgs) -> Access {
    if args.req.user.is_some()
        && args.req.user.is_some()
        && args.req.user.prop("roles").list().is_some_and(|items| {
            items
                .iter()
                .any(|individual_role| individual_role.is("admin"))
        })
    {
        return Access::Allow;
    }
    Access::Where(field("_status").equals("published"))
}
