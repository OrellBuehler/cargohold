use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Label, Labels,
    Result, document, rich_text, text,
};

pub fn posts_exports_only() -> Collection {
    Collection::new("posts-exports-only")
        .labels(Labels::new("Posts Exports Only", "Posts Exports Only"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns([
                    "id",
                    "title",
                    "disabledForImportExport",
                    "_status",
                    "content",
                    "updatedAt",
                    "createdAt",
                ]),
        )
        .read_access(posts_exports_only_read_access)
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
        .field(
            text("disabledForImportExport")
                .custom(document! { "plugin-import-export": { "disabled": true } }),
        )
}

// Not ported yet: plugin-import-export/collections/PostsExportsOnly.ts:27
//
// ({ req }) => {
//   if (!req.user) {
//     return false
//   }
//   return req.user.email === devUser.email
// }
fn posts_exports_only_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-import-export/collections/PostsExportsOnly.ts:27",
    ))
}
