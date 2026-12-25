use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions, Label, Labels, document,
    js::{Js, Prop},
    rich_text, text,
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

fn posts_exports_only_read_access(args: AccessArgs) -> bool {
    if args.req.user.is_none() {
        return false;
    }
    args.req.user.prop("email").is("dev@payloadcms.com")
}
