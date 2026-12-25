use cargohold::{Collection, CollectionAdmin, rich_text, text};

// Not ported yet: content: editor (lexicalEditor), _community/collections/Posts/index.ts:20
pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(rich_text("content"))
        .versions(false)
}
