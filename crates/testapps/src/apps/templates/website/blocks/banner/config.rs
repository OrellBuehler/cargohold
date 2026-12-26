use cargohold::{
    Block, rich_text,
    richtext::{fixed_toolbar_feature, inline_toolbar_feature, lexical},
    select,
};

pub fn banner() -> Block {
    Block::new("banner")
        .field(
            select(
                "style",
                [
                    ("info", "Info"),
                    ("warning", "Warning"),
                    ("error", "Error"),
                    ("success", "Success"),
                ],
            )
            .default_value("info")
            .required(),
        )
        .field(
            rich_text("content")
                .editor(lexical().features_with(|args| {
                    let mut features = args.root_features;
                    features.extend([fixed_toolbar_feature().into(), inline_toolbar_feature()]);
                    features
                }))
                .without_label()
                .required(),
        )
        .interface_name("BannerBlock")
}
