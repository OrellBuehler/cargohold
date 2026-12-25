use cargohold::{Collection, Labels, rich_text};

// Not ported yet: custom_frontend_views: editor (lexicalEditor), lexical/collections/LexicalViewsFrontend/index.ts:25
pub fn lexical_views_frontend() -> Collection {
    Collection::new("lexical-views-frontend")
        .field(rich_text("customFrontendViews"))
        .labels(Labels::new(
            "Lexical Views Frontend",
            "Lexical Views Frontend",
        ))
        .versions(false)
}
