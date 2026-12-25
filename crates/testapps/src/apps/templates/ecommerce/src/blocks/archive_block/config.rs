use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels,
    js::{Js, Prop},
    number, relationship, rich_text, select,
};

// Not ported yet: intro_content: editor (lexicalEditor), src/blocks/ArchiveBlock/config.ts:17
pub fn archive() -> Block {
    Block::new("archive")
        .interface_name("ArchiveBlock")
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
            select("relationTo", [("products", "Products")])
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("collection")
                }))
                .default_value("products")
                .label("Collections To Show"),
        )
        .field(
            relationship("categories", "categories")
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("collection")
                }))
                .has_many(true)
                .label("Categories To Show"),
        )
        .field(
            number("limit")
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| {
                            args.sibling_data.prop("populateBy").is("collection")
                        })
                        .step(1),
                )
                .default_value(10)
                .label("Limit"),
        )
        .field(
            relationship("selectedDocs", ["products"])
                .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                    args.sibling_data.prop("populateBy").is("selection")
                }))
                .has_many(true)
                .label("Selection"),
        )
        .labels(Labels::new("Archive", "Archives"))
}
