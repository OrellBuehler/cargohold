use cargohold::{
    FieldAdmin, Global, array, checkbox, document, group, radio, relationship, row, select, text,
};

use crate::apps::live_preview::fields::link;

pub fn footer() -> Global {
    Global::new("footer")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(
            array("navItems").max_rows(6).field(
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
                                    .admin(FieldAdmin::new().condition(link::reference_condition)),
                            )
                            .field(
                                text("url")
                                    .label("Custom URL")
                                    .required()
                                    .admin(FieldAdmin::new().condition(link::url_condition)),
                            )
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
                        .admin(
                            FieldAdmin::new()
                                .description("Choose how the link should be rendered."),
                        ),
                    ),
            ),
        )
        .versions(false)
}
