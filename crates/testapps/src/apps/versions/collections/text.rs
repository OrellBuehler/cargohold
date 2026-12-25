use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Where, field, js::Prop, relationship, text,
};

pub fn text_collection() -> Collection {
    Collection::new("text")
        .read_access(text_read_access)
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").required())
        .field(relationship("owner", "users"))
        .versions(false)
}

fn text_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_none() {
        return Access::Deny;
    }
    Access::Where(Where::any_of([
        field("owner").equals(args.req.user.prop("id").cloned()),
        field("owner").exists(false),
    ]))
}
