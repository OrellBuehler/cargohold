use cargohold::{
    Collection, rich_text,
    richtext::{debug_jsx_converter_feature, lexical},
};

pub fn lexical_jsx_converter() -> Collection {
    Collection::new("lexical-jsx-converter")
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(debug_jsx_converter_feature());
                features
            })),
        )
        .versions(false)
}
