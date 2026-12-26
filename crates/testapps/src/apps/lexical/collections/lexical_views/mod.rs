pub mod blocks;

use cargohold::{
    Block, Collection, Labels, json, rich_text,
    richtext::{Feature, blocks_feature, lexical},
    text,
};

fn views_test_block() -> Block {
    Block::new("viewsTestBlock")
        .field(text("text"))
        .interface_name("ViewsTestBlock")
}

pub fn debug_views_jsx_converter_feature(kind: &str) -> Feature {
    Feature::new("jsxViewsConverter")
        .client("./collections/LexicalViews/viewsJSXConverter/client/index.js#DebugViewsJsxConverterFeatureClient")
        .client_props(json!({ "type": kind }))
}

pub fn lexical_views() -> Collection {
    Collection::new("lexical-views")
        .field(
            rich_text("customDefaultView").editor(
                lexical()
                    .features_with(|args| {
                        let mut features = args.default_features;
                        features.extend([
                            blocks_feature().block(views_test_block()).into(),
                            debug_views_jsx_converter_feature("default"),
                        ]);
                        features
                    })
                    .views("./collections/LexicalViews/views.js#lexicalViews"),
            ),
        )
        .field(
            rich_text("vanillaView").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(blocks_feature().block(views_test_block()).into());
                features
            })),
        )
        .labels(Labels::new("Lexical Views", "Lexical Views"))
        .versions(false)
}
