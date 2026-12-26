use cargohold::{Access, AccessArgs, Where, field, now_iso};

pub fn visible_now(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    let now = now_iso();
    Access::Where(Where::all_of([
        field("publishedAt").less_than_equal(now.clone()),
        Where::any_of([
            field("expiresAt").exists(false),
            field("expiresAt").greater_than(now.clone()),
        ]),
    ]))
}
