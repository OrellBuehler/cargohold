use cargohold::{
    FieldAccessArgs,
    js::{Js, Prop},
};

pub fn customer_only_field_access(args: FieldAccessArgs) -> bool {
    if args.req.user.is_some() {
        return args.req.user.is_some()
            && args.req.user.prop("roles").list().is_some_and(|items| {
                items
                    .iter()
                    .any(|individual_role| individual_role.is("customer"))
            });
    }
    false
}
