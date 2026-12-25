use cargohold::{
    Block, ConditionArgs, FieldAdmin, GraphqlBlock, Labels, checkbox,
    js::{Js, Prop},
    relationship, rich_text,
};

// Not ported yet: intro_content: editor (lexicalEditor), src/blocks/Form/config.ts:31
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
                .label("Intro Content"),
        )
        .graphql(GraphqlBlock {
            singular_name: Some("FormBlock".into()),
        })
        .labels(Labels::new("Form Block", "Form Blocks"))
}
