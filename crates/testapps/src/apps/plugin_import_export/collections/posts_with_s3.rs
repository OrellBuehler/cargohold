use cargohold::{Collection, CollectionAdmin, CollectionVersions, Label, text};

pub fn posts_with_s3() -> Collection {
    Collection::new("posts-with-s3")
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
}
