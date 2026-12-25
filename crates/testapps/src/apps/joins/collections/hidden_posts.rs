use cargohold::{Collection, CollectionAdmin, relationship, text};

pub fn hidden_posts() -> Collection {
    Collection::new("hidden-posts")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .hidden(true)
                .default_columns(["title", "category"]),
        )
        .field(text("title"))
        .field(relationship("category", "categories"))
        .versions(false)
}
