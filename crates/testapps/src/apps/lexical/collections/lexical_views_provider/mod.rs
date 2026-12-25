pub mod blocks;

use cargohold::{
    Block, Collection, FieldAdmin, FieldComponents, Labels, group, rich_text,
    richtext::{blocks_feature, lexical},
    select, text,
};

fn content_block() -> Block {
    Block::new("content-block")
        .field(text("title").required())
        .field(rich_text("richText").editor(
            lexical().views("./collections/LexicalViewsProvider/views.js#lexicalProviderViews"),
        ))
        .interface_name("ViewsProviderContentBlock")
}

fn banner() -> Block {
    Block::new("banner")
        .field(
            select("type", [("normal", "Normal"), ("important", "Important")])
                .default_value("normal")
                .required(),
        )
        .field(text("title").required())
        .field(rich_text("content").editor(lexical()))
        .interface_name("ProviderBannerBlock")
}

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
                .field(
                    rich_text("richTextField").editor(
                        lexical()
                            .features_with(|args| {
                                let mut features = args.default_features;
                                features.push(
                                    blocks_feature()
                                        .block(content_block())
                                        .block(banner())
                                        .into(),
                                );
                                features
                            })
                            .views("./collections/LexicalViewsProvider/views.js#lexicalProviderViews"),
                    ),
                ),
        )
        .labels(Labels::new(
            "Lexical Views Provider",
            "Lexical Views Provider",
        ))
        .versions(false)
}
