pub mod blocks;

use cargohold::{
    Block, Collection, Labels, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

fn views_test_block() -> Block {
    Block::new("viewsTestBlock")
        .field(text("text"))
        .interface_name("ViewsTestBlock")
}

// Not ported yet: custom_default_view: editor.features, lexical/collections/LexicalViews/index.ts:24
pub fn lexical_views() -> Collection {
    Collection::new("lexical-views")
        .field(
            rich_text("customDefaultView").editor(
                lexical()
                    .features_with(|args| {
                        let mut features = args.default_features;
                        features.push(blocks_feature().block(views_test_block()).into());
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
