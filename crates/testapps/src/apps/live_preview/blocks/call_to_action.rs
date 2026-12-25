use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels, array, checkbox, document, group,
    js::{Js, Prop},
    radio, relationship, rich_text, row, select, text,
};

use crate::apps::live_preview::fields::invert_background;

// Not ported yet: rich_text: editor (lexicalEditor), live-preview/blocks/CallToAction/index.ts:20
pub fn call_to_action() -> Block {
    Block::new("cta")
        .labels(Labels::new("Call to Action", "Calls to Action"))
        .field(invert_background::invert_background())
        .field(rich_text("richText").label("Rich Text"))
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
                                        .admin(FieldAdmin::new().condition(
                                            |args: ConditionArgs| {
                                                args.sibling_data.prop("type").is("reference")
                                            },
                                        )),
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
                                    ("primary", "Primary Button"),
                                    ("secondary", "Secondary Button"),
                                ],
                            )
                            .default_value("primary")
                            .admin(
                                FieldAdmin::new()
                                    .description("Choose how the link should be rendered."),
                            ),
                        ),
                )
                .max_rows(2),
        )
}
