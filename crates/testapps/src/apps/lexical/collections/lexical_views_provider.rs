use cargohold::{Collection, FieldAdmin, FieldComponents, Labels, group, rich_text};

// Not ported yet: rich_text_field: editor (lexicalEditor), lexical/collections/LexicalViewsProvider/index.ts:25
pub fn lexical_views_provider() -> Collection {
    Collection::new("lexical-views-provider")
        .field(
            group("viewProviderWrapper")
                .admin(
                    FieldAdmin::new()
                        .hide_gutter(true)
                        .components(FieldComponents {
                            field: Some("./collections/LexicalViewsProvider/ViewProviderGroupWrapper.js#ViewProviderGroupWrapper".into()),
                            ..FieldComponents::default()
                        }),
                )
                .field(rich_text("richTextField")),
        )
        .labels(Labels::new(
            "Lexical Views Provider",
            "Lexical Views Provider",
        ))
        .versions(false)
}
