use cargohold::{
    ConditionArgs, Field, FieldAdmin, array, checkbox, document, group,
    js::{Js, Prop},
    radio, relationship, rich_text,
    richtext::{fixed_toolbar_feature, heading_feature, inline_toolbar_feature, lexical},
    row, select, text, upload,
};

pub fn hero() -> Field {
    group("hero")
        .field(
            select(
                "type",
                [
                    ("none", "None"),
                    ("highImpact", "High Impact"),
                    ("mediumImpact", "Medium Impact"),
                    ("lowImpact", "Low Impact"),
                ],
            )
            .default_value("lowImpact")
            .label("Type")
            .required(),
        )
        .field(
            rich_text("richText")
                .editor(lexical().features_with(|args| {
                    let mut features = args.root_features;
                    features.extend([
                        heading_feature()
                            .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                            .into(),
                        fixed_toolbar_feature().into(),
                        inline_toolbar_feature(),
                    ]);
                    features
                }))
                .without_label(),
        )
        .field(
            array("links")
                .field(
                    group("link")
                        .admin(FieldAdmin::new().hide_gutter(true))
                        .field(
                            row()
                                .field(
                                    radio(
                                        "type",
                                        [("reference", "Internal link"), ("custom", "Custom URL")],
                                    )
                                    .admin(FieldAdmin::new().layout("horizontal").width("50%"))
                                    .default_value("reference"),
                                )
                                .field(
                                    checkbox("newTab")
                                        .admin(
                                            FieldAdmin::new()
                                                .style(document! { "alignSelf": "flex-end" })
                                                .width("50%"),
                                        )
                                        .label("Open in new tab"),
                                ),
                        )
                        .field(
                            row()
                                .field(
                                    relationship("reference", ["pages", "posts"])
                                        .admin(FieldAdmin::new().condition(
                                            |args: ConditionArgs| {
                                                args.sibling_data.prop("type").is("reference")
                                            },
                                        ))
                                        .label("Document to link to")
                                        .required(),
                                )
                                .field(
                                    text("url")
                                        .admin(FieldAdmin::new().condition(
                                            |args: ConditionArgs| {
                                                args.sibling_data.prop("type").is("custom")
                                            },
                                        ))
                                        .label("Custom URL")
                                        .required(),
                                )
                                .field(
                                    text("label")
                                        .admin(FieldAdmin::new().width("50%"))
                                        .label("Label")
                                        .required(),
                                ),
                        )
                        .field(
                            select(
                                "appearance",
                                [("default", "Default"), ("outline", "Outline")],
                            )
                            .admin(
                                FieldAdmin::new()
                                    .description("Choose how the link should be rendered."),
                            )
                            .default_value("default"),
                        ),
                )
                .admin(FieldAdmin::new().init_collapsed(true))
                .max_rows(2),
        )
        .field(
            upload("media", "media")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    ["highImpact", "mediumImpact"]
                        .iter()
                        .any(|item| args.sibling_data.prop("type").is(item))
                }))
                .required(),
        )
        .without_label()
        .into()
}
