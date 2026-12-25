use cargohold::{Collection, CollectionAdmin, text, textarea};

pub fn posts_with_limits() -> Collection {
    Collection::new("posts-with-limits")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["id", "title", "updatedAt", "createdAt"]),
        )
        .field(text("title").required())
        .field(textarea("content"))
        .versions(false)
}
