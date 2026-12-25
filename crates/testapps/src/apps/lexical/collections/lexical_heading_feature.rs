use cargohold::{
    Collection, Labels, rich_text,
    richtext::{fixed_toolbar_feature, heading_feature, lexical},
};

pub fn lexical_heading_feature() -> Collection {
    Collection::new("lexical-heading-feature")
        .labels(Labels::new(
            "Lexical Heading Feature",
            "Lexical Heading Feature",
        ))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    fixed_toolbar_feature().into(),
                    heading_feature().enabled_heading_sizes(["h4", "h2"]).into(),
                ]);
                features
            })),
        )
        .versions(false)
}
