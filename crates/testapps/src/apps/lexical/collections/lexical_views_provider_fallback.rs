use cargohold::{
    Collection, FieldAdmin, FieldComponents, Labels, group, rich_text, richtext::lexical,
};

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
                .field(rich_text("richTextField").editor(lexical().views("./collections/LexicalViewsProviderFallback/views.js#lexicalProviderFallbackViews"))),
        )
        .labels(Labels::new(
            "Lexical Views Provider Fallback",
            "Lexical Views Provider Fallback",
        ))
        .versions(false)
}
