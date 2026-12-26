use cargohold::{
    FieldAccessArgs,
    js::{Js, Prop},
};

pub fn customer_only_field_access(args: FieldAccessArgs) -> bool {
    if args.req.user.is_some() {
        return args.req.user.prop("roles").includes("customer");
    }
    false
}
