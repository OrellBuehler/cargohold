use cargohold::{
    Collection, CollectionVersions, Error, FieldAccessArgs, Result, relationship, select, text,
};

pub fn draft_join_articles() -> Collection {
    Collection::new("draft-join-articles")
        .versions(CollectionVersions::new().drafts(true))
        .read_access(|_| true)
        .field(relationship("localizedWorkspace", "draft-join-workspaces").localized())
        .field(text("title").localized())
        .field(select("tags", ["included", "excluded"]).has_many(true))
        .field(
            relationship("workspace", "draft-join-workspaces").read_access(workspace_read_access),
        )
        .field(relationship("project", "draft-join-projects"))
}

// Not ported yet: joins/collections/DraftJoinArticles.ts:22
//
// ({ req }) => !req.context.hideWorkspaceMembership
fn workspace_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "joins/collections/DraftJoinArticles.ts:22",
    ))
}
