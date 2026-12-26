use cargohold::{
    Access, AccessArgs, field,
    js::{Js, Prop},
};

pub fn is_document_owner(args: AccessArgs) -> Access {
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
    if args.req.user.prop("id").is_truthy() {
        return Access::Where(field("customer").equals(args.req.user.prop("id").cloned()));
    }
    Access::Deny
}
