use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result,
    relationship, select, text,
};

pub fn multi_tenant_posts() -> Collection {
    Collection::new("multi-tenant-posts")
        .update_access(multi_tenant_posts_update_access)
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

// Not ported yet: plugin-multi-tenant/collections/MultiTenantPosts.ts:8
//
// ({ req }) => req.context.allowMultiTenantPostUpdate !== false
fn multi_tenant_posts_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/collections/MultiTenantPosts.ts:8",
    ))
}
