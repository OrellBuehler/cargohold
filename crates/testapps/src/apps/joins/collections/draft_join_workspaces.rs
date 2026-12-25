use cargohold::{Collection, Error, FieldAccessArgs, Result, join, text};

pub fn draft_join_workspaces() -> Collection {
    Collection::new("draft-join-workspaces")
        .read_access(|_| true)
        .field(text("title"))
        .field(
            join(
                "documents",
                ["draft-join-articles", "draft-join-notes"],
                "workspace",
            )
            .read_access(documents_read_access),
        )
}

// Not ported yet: joins/collections/DraftJoinWorkspaces.ts:26
//
// ({ doc, req }) =>
// !req.context.hideWorkspaceMembership || doc?.title === 'Visible workspace'
fn documents_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "joins/collections/DraftJoinWorkspaces.ts:26",
    ))
}
