use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Label, Labels,
    Result, rich_text, text,
};

pub fn posts_imports_only() -> Collection {
    Collection::new("posts-imports-only")
        .labels(Labels::new("Posts Imports Only", "Posts Imports Only"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns([
                    "id",
                    "title",
                    "_status",
                    "content",
                    "updatedAt",
                    "createdAt",
                ]),
        )
        .create_access(posts_imports_only_create_access)
        .update_access(posts_imports_only_update_access)
        .versions(CollectionVersions::new().drafts(true))
        .field(
            text("title")
                .label(Label::languages([
                    ("en", "Title"),
                    ("es", "Título"),
                    ("de", "Titel"),
                ]))
                .required(),
        )
        .field(rich_text("content"))
}

// Not ported yet: plugin-import-export/collections/PostsImportsOnly.ts:19
//
// ({ req }) => {
//   if (!req.user) {
//     return false
//   }
//   return req.user.email === devUser.email
// }
fn posts_imports_only_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-import-export/collections/PostsImportsOnly.ts:19",
    ))
}

// Not ported yet: plugin-import-export/collections/PostsImportsOnly.ts:25
//
// ({ req }) => {
//   if (!req.user) {
//     return false
//   }
//   return req.user.email === devUser.email
// }
fn posts_imports_only_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-import-export/collections/PostsImportsOnly.ts:25",
    ))
}
