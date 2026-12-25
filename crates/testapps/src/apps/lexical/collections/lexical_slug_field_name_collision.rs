use cargohold::{
    Collection, Labels, rich_text,
    richtext::{fixed_toolbar_feature, lexical},
};

pub fn lexical_slug_field_name_collision() -> Collection {
    Collection::new("collision")
        .labels(Labels::new(
            "Lexical Slug Field Name Collision",
            "Lexical Slug Field Name Collision",
        ))
        .field(
            rich_text("collision").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(fixed_toolbar_feature().into());
                features
            })),
        )
        .versions(false)
}
