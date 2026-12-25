use cargohold::{Collection, Labels, rich_text};

// Not ported yet: custom_default_view: editor (lexicalEditor), lexical/collections/LexicalViews/index.ts:24
// Not ported yet: vanilla_view: editor (lexicalEditor), lexical/collections/LexicalViews/index.ts:38
pub fn lexical_views() -> Collection {
    Collection::new("lexical-views")
        .field(rich_text("customDefaultView"))
        .field(rich_text("vanillaView"))
        .labels(Labels::new("Lexical Views", "Lexical Views"))
        .versions(false)
}
