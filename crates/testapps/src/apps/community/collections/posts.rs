use cargohold::{Collection, CollectionAdmin, rich_text, richtext::lexical, text};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(rich_text("content").editor(lexical()))
        .versions(false)
}
