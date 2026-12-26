use cargohold::{
    Access, AccessArgs, field,
    js::{Js, Prop},
};

pub fn is_document_owner(args: AccessArgs) -> Access {
    if args.req.user.prop("roles").includes("admin") {
        return true.into();
    }
    match args.req.user.prop("id").filter(|id| id.is_truthy()) {
        Some(id) => field("customer").equals(id.clone()).into(),
        None => false.into(),
    }
}
