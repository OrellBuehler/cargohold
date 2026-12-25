use cargohold::{Collection, CollectionAdmin, CollectionVersions, Label, rich_text, text};

pub fn posts_no_jobs_queue() -> Collection {
    Collection::new("posts-no-jobs-queue")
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
        .field(rich_text("content"))
}
