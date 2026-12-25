use cargohold::{
    ConditionArgs, Field, FieldAdmin, group,
    js::{Js, Prop},
    rich_text,
    richtext::lexical,
    select, upload,
};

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
        .field(rich_text("richText").label("Rich Text").editor(lexical()))
        .field(
            upload("media", "media").required().admin(
                FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("type").is("highImpact")
                }),
            ),
        )
        .into()
}
