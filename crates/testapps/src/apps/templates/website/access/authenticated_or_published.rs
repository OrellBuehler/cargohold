use cargohold::{Access, AccessArgs, field};

pub fn authenticated_or_published(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(field("_status").equals("published"))
}
