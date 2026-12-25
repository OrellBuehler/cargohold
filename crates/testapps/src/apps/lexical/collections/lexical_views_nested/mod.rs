pub mod blocks;

use cargohold::{
    Block, Collection, Labels, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

fn nested_content() -> Block {
    Block::new("nested-content")
        .field(text("label").required())
        .field(rich_text("nestedRichText").editor(
            lexical().views("./collections/LexicalViewsNested/views.js#lexicalNestedViews"),
        ))
        .interface_name("NestedContentBlock")
}

pub fn lexical_views_nested() -> Collection {
    Collection::new("lexical-views-nested")
        .field(
            rich_text("parentRichText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(blocks_feature().block(nested_content()).into());
                features
            })),
        )
        .labels(Labels::new("Lexical Views Nested", "Lexical Views Nested"))
        .versions(false)
}
