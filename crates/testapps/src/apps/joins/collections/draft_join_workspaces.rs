use cargohold::{
    Collection, FieldAccessArgs, join,
    js::{Js, Prop, When},
    text,
};

use crate::apps::{db_adapters, helpers::shared::is_mongoose};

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
        .when(
            is_mongoose::mongoose_list().includes(db_adapters::get_current_database_adapter()),
            |options| {
                options.field(join(
                    "localizedDocuments",
                    ["draft-join-articles", "draft-join-notes"],
                    "localizedWorkspace",
                ))
            },
        )
}
