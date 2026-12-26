pub mod blocks;

use cargohold::{
    Block, Collection, Labels, rich_text,
    richtext::{blocks_feature, fixed_toolbar_feature, lexical},
    select, text,
};

use crate::apps::lexical::collections::lexical_views::debug_views_jsx_converter_feature;

fn banner() -> Block {
    Block::new("banner")
        .field(
            select("type", [("normal", "Normal"), ("important", "Important")])
                .default_value("normal")
                .required(),
        )
        .field(text("title").required())
        .field(rich_text("content").editor(
            lexical().views("./collections/LexicalViewsFrontend/views.js#lexicalFrontendViews"),
        ))
        .interface_name("BannerBlock")
}

pub fn lexical_views_frontend() -> Collection {
    Collection::new("lexical-views-frontend")
        .field(
            rich_text("customFrontendViews").editor(
                lexical()
                    .features_with(|args| {
                        let mut features = args.default_features;
                        features.extend([
                            fixed_toolbar_feature().into(),
                            blocks_feature().block(banner()).into(),
                            debug_views_jsx_converter_feature("frontend"),
                        ]);
                        features
                    })
                    .views("./collections/LexicalViewsFrontend/views.js#lexicalFrontendViews"),
            ),
        )
        .labels(Labels::new(
            "Lexical Views Frontend",
            "Lexical Views Frontend",
        ))
        .versions(false)
}
