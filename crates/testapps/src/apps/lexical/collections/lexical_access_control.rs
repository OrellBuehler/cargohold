use cargohold::{Collection, CollectionAdmin, rich_text, text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalAccessControl/index.ts:24
pub fn lexical_access_control() -> Collection {
    Collection::new("lexical-access-control")
        .read_access(|_| true)
        .create_access(|_| false)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(rich_text("richText"))
        .versions(false)
}
