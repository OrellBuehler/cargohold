use cargohold::{Collection, CollectionAdmin, number, text};

pub fn posts_with_hooks_jobs() -> Collection {
    Collection::new("posts-with-hooks-jobs")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(number("count"))
        .versions(false)
}
