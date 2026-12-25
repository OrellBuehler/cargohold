use cargohold::{
    Collection, FieldAccessArgs, join,
    js::{Js, Prop},
    text,
};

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
            .read_access(|args: FieldAccessArgs| {
                !args.req.context.get("hideWorkspaceMembership").is_truthy()
                    || args.doc.prop("title").is("Visible workspace")
            }),
        )
}
