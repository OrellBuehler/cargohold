use cargohold::{Collection, CollectionAdmin, FieldAdmin, Label, Labels, rich_text, text};

pub fn posts() -> Collection {
    Collection::new("posts")
        .labels(Labels::new(
            Label::languages([("en", "Post"), ("ar", "منشور")]),
            Label::languages([("en", "Posts"), ("ar", "منشورات")]),
        ))
        .admin(
            CollectionAdmin::new()
                .description(Label::languages([("en", "Description"), ("ar", "وصف")]))
                .list_searchable_fields(["title", "description"])
                .use_as_title("title")
                .default_columns(["id", "title", "description"]),
        )
        .field(
            text("title")
                .label(Label::languages([("en", "Title"), ("ar", "عنوان")]))
                .admin(FieldAdmin::new().rtl(false)),
        )
        .field(
            text("description")
                .localized()
                .admin(FieldAdmin::new().rtl(true)),
        )
        .field(rich_text("content").localized())
        .versions(false)
}
