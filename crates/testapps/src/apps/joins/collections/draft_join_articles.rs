use cargohold::{
    Collection, CollectionVersions, FieldAccessArgs, js::Js, relationship, select, text,
};

pub fn draft_join_articles() -> Collection {
    Collection::new("draft-join-articles")
        .versions(CollectionVersions::new().drafts(true))
        .read_access(|_| true)
        .field(relationship("localizedWorkspace", "draft-join-workspaces").localized())
        .field(text("title").localized())
        .field(select("tags", ["included", "excluded"]).has_many(true))
        .field(
            relationship("workspace", "draft-join-workspaces").read_access(
                |args: FieldAccessArgs| {
                    !args.req.context.get("hideWorkspaceMembership").is_truthy()
                },
            ),
        )
        .field(relationship("project", "draft-join-projects"))
}
