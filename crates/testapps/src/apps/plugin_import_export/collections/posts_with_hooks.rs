use cargohold::{Collection, CollectionAdmin, document, number, text};

// Not ported yet: email: a function in data, plugin-import-export/collections/PostsWithHooks.ts:28
pub fn posts_with_hooks() -> Collection {
    Collection::new("posts-with-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(text("email").custom(document! {
            "plugin-import-export": { "hooks": { "beforeImport": { "$function": true } } },
        }))
        .versions(false)
}
