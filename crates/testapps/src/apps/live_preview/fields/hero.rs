use cargohold::{
    ConditionArgs, Field, FieldAdmin, group,
    js::{Js, Prop},
    rich_text, select, upload,
};

// Not ported yet: rich_text: editor (lexicalEditor), live-preview/fields/hero.ts:35
pub fn hero() -> Field {
    group("hero")
        .without_label()
        .field(
            select(
                "type",
                [
                    ("none", "None"),
                    ("highImpact", "High Impact"),
                    ("lowImpact", "Low Impact"),
                ],
            )
            .label("Type")
            .required()
            .default_value("lowImpact"),
        )
        .field(rich_text("richText").label("Rich Text"))
        .field(
            upload("media", "media").required().admin(
                FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("type").is("highImpact")
                }),
            ),
        )
        .into()
}
