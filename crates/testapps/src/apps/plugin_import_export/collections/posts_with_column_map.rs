use cargohold::{Collection, CollectionAdmin, document, number, text};

// Not ported yet: shared_name: a function in data, plugin-import-export/collections/PostsWithColumnMap.ts:31
pub fn posts_with_column_map() -> Collection {
    Collection::new("posts-with-column-map")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("excerpt"))
        .field(number("count"))
        .field(text("sharedName").custom(document! {
            "plugin-import-export": { "hooks": { "beforeExport": { "$function": true } } },
        }))
        .versions(false)
}
