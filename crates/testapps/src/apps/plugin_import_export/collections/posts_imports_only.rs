use cargohold::{
    AccessArgs, Collection, CollectionAdmin, CollectionVersions, Label, Labels,
    js::{Js, Prop},
    rich_text, text,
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

fn posts_imports_only_create_access(args: AccessArgs) -> bool {
    if args.req.user.is_none() {
        return false;
    }
    args.req.user.prop("email").is("dev@payloadcms.com")
}

fn posts_imports_only_update_access(args: AccessArgs) -> bool {
    if args.req.user.is_none() {
        return false;
    }
    args.req.user.prop("email").is("dev@payloadcms.com")
}
