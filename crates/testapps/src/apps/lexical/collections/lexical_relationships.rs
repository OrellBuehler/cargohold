use cargohold::{
    Collection, CollectionVersions, rich_text,
    richtext::{fixed_toolbar_feature, lexical, relationship_feature, upload_feature},
};

pub fn lexical_relationships_fields() -> Collection {
    Collection::new("lexical-relationship-fields")
        .read_access(|_| true)
        .versions(CollectionVersions::new().drafts(true))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    relationship_feature()
                        .enabled_collections(["array-fields"])
                        .into(),
                    upload_feature().enabled_collections(["uploads"]).into(),
                ]);
                features
            })),
        )
        .field(
            rich_text("richText2").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    relationship_feature().into(),
                    fixed_toolbar_feature().into(),
                ]);
                features
            })),
        )
        .field(
            rich_text("richText3").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.push(upload_feature().disabled_collections(["uploads"]).into());
                features
            })),
        )
        .field(
            rich_text("richTextLocalized")
                .localized()
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        relationship_feature()
                            .enabled_collections(["array-fields"])
                            .into(),
                        upload_feature().enabled_collections(["uploads"]).into(),
                    ]);
                    features
                })),
        )
}
