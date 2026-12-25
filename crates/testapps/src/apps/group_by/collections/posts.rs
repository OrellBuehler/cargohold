use cargohold::{
    Collection, CollectionAdmin, DisabledIn, FieldAdmin, checkbox, date, group, relationship, tabs,
    text, unnamed_tab,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "category", "createdAt", "updatedAt"]),
        )
        .enable_query_presets(true)
        .trash(true)
        .field(text("title"))
        .field(relationship("category", "categories"))
        .field(
            text("virtualTitleFromCategory")
                .virtual_path("category.title")
                .admin(FieldAdmin::new().disabled(DisabledIn {
                    group_by: Some(true),
                    ..DisabledIn::default()
                })),
        )
        .field(relationship("page", "pages"))
        .field(text("virtualTitleFromPage").virtual_path("page.title"))
        .field(checkbox("checkbox"))
        .field(date("date"))
        .field(tabs().tab(unnamed_tab("Tab 1").field(text("tab1Field"))))
        .field(
            group("meta")
                .field(text("metaTitle"))
                .field(text("metaDescription").without_label()),
        )
        .versions(false)
}
