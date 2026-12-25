use cargohold::{
    ConditionArgs, FieldAdmin, FieldComponents, Global, array, checkbox, document, group,
    js::{Js, Prop},
    radio, relationship, row, text,
};

use crate::apps::templates::website::src::header::hooks::revalidate_header;

pub fn header() -> Global {
    Global::new("header")
        .read_access(|_| true)
        .field(
            array("navItems")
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
                        ),
                )
                .max_rows(6)
                .admin(
                    FieldAdmin::new()
                        .init_collapsed(true)
                        .components(FieldComponents {
                            row_label: Some("@/Header/RowLabel#RowLabel".into()),
                            ..FieldComponents::default()
                        }),
                ),
        )
        .after_change(revalidate_header::revalidate_header)
        .versions(false)
}
