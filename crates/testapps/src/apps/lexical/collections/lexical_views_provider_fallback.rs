use cargohold::{Collection, FieldAdmin, FieldComponents, Labels, group, rich_text};

// Not ported yet: rich_text_field: editor (lexicalEditor), lexical/collections/LexicalViewsProviderFallback/index.ts:36
pub fn lexical_views_provider_fallback() -> Collection {
    Collection::new("lexical-views-provider-fallback")
        .field(
            group("fallbackViewWrapper")
                .admin(
                    FieldAdmin::new()
                        .hide_gutter(true)
                        .components(FieldComponents {
                            field: Some("./collections/LexicalViewsProviderFallback/ViewProviderFallbackWrapper.js#ViewProviderFallbackWrapper".into()),
                            ..FieldComponents::default()
                        }),
                )
                .field(rich_text("richTextField")),
        )
        .labels(Labels::new(
            "Lexical Views Provider Fallback",
            "Lexical Views Provider Fallback",
        ))
        .versions(false)
}
