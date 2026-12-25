use cargohold::{Collection, FieldAdmin, FieldComponents, Labels, group, rich_text};

// Not ported yet: rich_text_field: editor (lexicalEditor), lexical/collections/LexicalViewsProviderDefault/index.ts:30
pub fn lexical_views_provider_default() -> Collection {
    Collection::new("lexical-views-provider-default")
        .field(
            group("defaultViewWrapper")
                .admin(
                    FieldAdmin::new()
                        .hide_gutter(true)
                        .components(FieldComponents {
                            field: Some("./collections/LexicalViewsProviderDefault/ViewProviderDefaultWrapper.js#ViewProviderDefaultWrapper".into()),
                            ..FieldComponents::default()
                        }),
                )
                .field(rich_text("richTextField")),
        )
        .labels(Labels::new(
            "Lexical Views Provider Default",
            "Lexical Views Provider Default",
        ))
        .versions(false)
}
