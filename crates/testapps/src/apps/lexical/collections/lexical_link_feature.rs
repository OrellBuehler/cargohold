use cargohold::{
    Autosave, Block, Collection, CollectionVersions, Drafts, Field, FieldAccessArgs, Labels,
    blocks,
    js::{Header, Js},
    rich_text,
    richtext::{fixed_toolbar_feature, lexical, link_feature, tree_view_feature, upload_feature},
    text, upload,
};

pub fn lexical_link_feature() -> Collection {
    Collection::new("lexical-link-feature")
        .labels(Labels::new("Lexical Link Feature", "Lexical Link Feature"))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    tree_view_feature(),
                    link_feature()
                        .fields(|args| {
                            let mut fields = args.default_fields;
                            for field in &mut fields {
                                if field.name() == Some("newTab") {
                                    field.default_value = Some(true.into());
                                }
                            }
                            fields.extend([
                                text("someText")
                                    .read_access(|args: FieldAccessArgs| {
                                        !args.req.headers.header("x-hide-lexical-fields").is("true")
                                    })
                                    .into(),
                                blocks("hyperlink").block(asset_link()).max_rows(1).into(),
                            ]);
                            fields
                        })
                        .into(),
                    fixed_toolbar_feature().into(),
                    upload_feature()
                        .collection("uploads", lexical_link_feature_fields())
                        .into(),
                ]);
                features
            })),
        )
        .versions(false)
}

pub fn lexical_link_feature_autosave() -> Collection {
    Collection::new("lexical-link-feature-autosave")
        .labels(Labels::new("Lexical Link Feature", "Lexical Link Feature"))
        .field(
            rich_text("richText").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    tree_view_feature(),
                    link_feature()
                        .fields(|args| {
                            let mut fields = args.default_fields;
                            for field in &mut fields {
                                if field.name() == Some("newTab") {
                                    field.default_value = Some(true.into());
                                }
                            }
                            fields.extend([
                                text("someText")
                                    .read_access(|args: FieldAccessArgs| {
                                        !args.req.headers.header("x-hide-lexical-fields").is("true")
                                    })
                                    .into(),
                                blocks("hyperlink").block(asset_link()).max_rows(1).into(),
                            ]);
                            fields
                        })
                        .into(),
                    fixed_toolbar_feature().into(),
                    upload_feature()
                        .collection("uploads", lexical_link_feature_fields())
                        .into(),
                ]);
                features
            })),
        )
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(8000),
                ..Autosave::default()
            })),
        )
}

fn asset_link() -> Block {
    Block::new("assetLink")
        .field(text("label").read_access(|args: FieldAccessArgs| {
            !args.req.headers.header("x-hide-lexical-fields").is("true")
        }))
        .field(upload("asset", "uploads"))
        .labels(Labels::new("Asset Link Block", "Asset Link Blocks"))
}

fn lexical_link_feature_fields() -> Vec<Field> {
    vec![text("caption").default_value("Server caption").into()]
}
