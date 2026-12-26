use cargohold::{
    AccessArgs,
    js::{Js, Prop},
};

pub fn is_admin(args: AccessArgs) -> bool {
    if args.req.user.is_some() {
        return args.req.user.is_some()
            && args.req.user.prop("roles").list().is_some_and(|items| {
                items
                    .iter()
                    .any(|individual_role| individual_role.is("admin"))
            });
    }
    false
}
