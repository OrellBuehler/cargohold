use cargohold::{Collection, Labels, rich_text};

// Not ported yet: parent_rich_text: editor (lexicalEditor), lexical/collections/LexicalViewsNested/index.ts:24
pub fn lexical_views_nested() -> Collection {
    Collection::new("lexical-views-nested")
        .field(rich_text("parentRichText"))
        .labels(Labels::new("Lexical Views Nested", "Lexical Views Nested"))
        .versions(false)
}
