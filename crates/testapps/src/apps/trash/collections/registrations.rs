use cargohold::{
    AfterChangeArgs, Collection, CollectionAdmin, FindById, Id, LocalApi, relationship, text,
};

pub fn registrations() -> Collection {
    Collection::new("registrations")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(relationship("post", "posts").required())
        .after_change(registrations_after_change)
}

async fn registrations_after_change(args: AfterChangeArgs) {
    if let Some(id) = args.data.get("post").and_then(Id::from_value) {
        let find = FindById::new("posts", id)
            .req(&args.req)
            .override_access(true);
        args.req.cms.find_by_id(find).await.ok();
    }
}
