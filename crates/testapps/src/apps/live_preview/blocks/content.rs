use cargohold::{
    Block, ConditionArgs, Field, FieldAdmin, array, checkbox, document, group,
    js::{Js, Prop},
    radio, relationship, rich_text, row, select, text,
};

use crate::apps::live_preview::fields::invert_background;

// Not ported yet: rich_text: editor (lexicalEditor), live-preview/blocks/Content/index.ts:36
fn column_fields() -> Vec<Field> {
    vec![
        select(
            "size",
            [
                ("oneThird", "One Third"),
                ("half", "Half"),
                ("twoThirds", "Two Thirds"),
                ("full", "Full"),
            ],
        )
        .default_value("oneThird")
        .into(),
        rich_text("richText").label("Rich Text").into(),
        checkbox("enableLink").into(),
        group("link")
            .admin(
                FieldAdmin::new()
                    .hide_gutter(true)
                    .condition(|args: ConditionArgs| {
                        args.sibling_data.prop("enableLink").is_truthy()
                    }),
            )
            .field(
                row()
                    .field(
                        radio(
                            "type",
                            [("reference", "Internal link"), ("custom", "Custom URL")],
                        )
                        .default_value("reference")
                        .admin(FieldAdmin::new().layout("horizontal").width("50%")),
                    )
                    .field(
                        checkbox("newTab").label("Open in new tab").admin(
                            FieldAdmin::new()
                                .width("50%")
                                .style(document! { "alignSelf": "flex-end" }),
                        ),
                    ),
            )
            .field(
                row()
                    .field(
                        relationship("reference", ["posts", "pages"])
                            .label("Document to link to")
                            .required()
                            .max_depth(1)
                            .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                                args.sibling_data.prop("type").is("reference")
                            })),
                    )
                    .field(text("url").label("Custom URL").required().admin(
                        FieldAdmin::new().condition(|args: ConditionArgs| {
                            args.sibling_data.prop("type").is("custom")
                        }),
                    ))
                    .field(
                        text("label")
                            .label("Label")
                            .required()
                            .admin(FieldAdmin::new().width("50%")),
                    ),
            )
            .field(
                select(
                    "appearance",
                    [
                        ("default", "Default"),
                        ("primary", "Primary Button"),
                        ("secondary", "Secondary Button"),
                    ],
                )
                .default_value("default")
                .admin(FieldAdmin::new().description("Choose how the link should be rendered.")),
            )
            .into(),
    ]
}

pub fn content() -> Block {
    Block::new("content")
        .field(invert_background::invert_background())
        .field(array("columns").fields(column_fields()))
}
