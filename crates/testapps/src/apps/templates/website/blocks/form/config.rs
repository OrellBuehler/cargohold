use cargohold::{
    Block, ConditionArgs, FieldAdmin, GraphqlBlock, Labels, checkbox,
    js::{Js, Prop},
    relationship, rich_text,
    richtext::{fixed_toolbar_feature, heading_feature, inline_toolbar_feature, lexical},
};

pub fn form_block() -> Block {
    Block::new("formBlock")
        .interface_name("FormBlock")
        .field(relationship("form", "forms").required())
        .field(checkbox("enableIntro").label("Enable Intro Content"))
        .field(
            rich_text("introContent")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("enableIntro").is_truthy()
                }))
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
                .label("Intro Content"),
        )
        .graphql(GraphqlBlock {
            singular_name: Some("FormBlock".into()),
        })
        .labels(Labels::new("Form Block", "Form Blocks"))
}
