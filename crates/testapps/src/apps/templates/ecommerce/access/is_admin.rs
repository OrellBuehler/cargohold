use cargohold::{
    AccessArgs,
    js::{Js, Prop},
};

pub fn is_admin(args: AccessArgs) -> bool {
    if args.req.user.is_some() {
        return args.req.user.prop("roles").includes("admin");
    }
    false
}
