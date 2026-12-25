use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions, js::Js, relationship, select, text,
};

pub fn multi_tenant_posts() -> Collection {
    Collection::new("multi-tenant-posts")
        .update_access(|args: AccessArgs| {
            !args.req.context.get("allowMultiTenantPostUpdate").is(false)
        })
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "category", "_status"])
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(text("description"))
        .field(select("category", ["target", "other"]))
        .field(relationship("parent", "multi-tenant-posts"))
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
}
