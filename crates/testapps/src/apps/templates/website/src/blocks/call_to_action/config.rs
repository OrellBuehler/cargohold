use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels, array, checkbox, document, group,
    js::{Js, Prop},
    radio, relationship, rich_text,
    richtext::{fixed_toolbar_feature, heading_feature, inline_toolbar_feature, lexical},
    row, select, text,
};

pub fn call_to_action() -> Block {
    Block::new("cta")
        .interface_name("CallToActionBlock")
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
        .labels(Labels::new("Call to Action", "Calls to Action"))
}
