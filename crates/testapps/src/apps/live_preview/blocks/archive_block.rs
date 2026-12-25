use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels,
    js::{Js, Prop},
    number, relationship, rich_text, select,
};

// Not ported yet: intro_content: editor (lexicalEditor), live-preview/blocks/ArchiveBlock/index.ts:16
pub fn archive() -> Block {
    Block::new("archive")
        .labels(Labels::new("Archive", "Archives"))
        .field(rich_text("introContent").label("Intro Content"))
        .field(
            select(
                "populateBy",
                [
                    ("collection", "Collection"),
                    ("selection", "Individual Selection"),
                ],
            )
            .default_value("collection"),
        )
        .field(
            select("relationTo", [("posts", "Posts")])
                .label("Collections To Show")
                .default_value("posts")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("collection")
                })),
        )
        .field(
            relationship("categories", "categories")
                .label("Categories To Show")
                .has_many(true)
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("collection")
                })),
        )
        .field(
            number("limit").label("Limit").default_value(10).admin(
                FieldAdmin::new()
                    .condition(|args: ConditionArgs| {
                        args.sibling_data.prop("populateBy").is("collection")
                    })
                    .step(1),
            ),
        )
        .field(
            relationship("selectedDocs", ["posts"])
                .label("Selection")
                .has_many(true)
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("selection")
                })),
        )
        .field(
            relationship("populatedDocs", ["posts"])
                .label("Populated Docs")
                .has_many(true)
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("This field is auto-populated after-read")
                        .condition(|args: ConditionArgs| {
                            args.sibling_data.prop("populateBy").is("collection")
                        }),
                ),
        )
        .field(
            number("populatedDocsTotal")
                .label("Populated Docs Total")
                .admin(
                    FieldAdmin::new()
                        .step(1)
                        .disabled(true)
                        .description("This field is auto-populated after-read")
                        .condition(|args: ConditionArgs| {
                            args.sibling_data.prop("populateBy").is("collection")
                        }),
                ),
        )
}
