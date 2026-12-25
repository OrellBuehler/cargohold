use cargohold::{
    Collection, rich_text,
    richtext::{fixed_toolbar_feature, lexical, tree_view_feature},
};

pub fn rich_text_collection() -> Collection {
    Collection::new("richText")
        .field(
            rich_text("lexical")
                .localized()
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([fixed_toolbar_feature().into(), tree_view_feature()]);
                    features
                })),
        )
        .versions(false)
}
