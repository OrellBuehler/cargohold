use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels,
    js::{Js, Prop},
    number, relationship, select,
};

pub fn carousel() -> Block {
    Block::new("carousel")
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
        .field(
            relationship("populatedDocs", ["products"])
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| {
                            args.sibling_data.prop("populateBy").is("collection")
                        })
                        .description("This field is auto-populated after-read")
                        .disabled(true),
                )
                .has_many(true)
                .label("Populated Docs"),
        )
        .field(
            number("populatedDocsTotal")
                .admin(
                    FieldAdmin::new()
                        .condition(|args: ConditionArgs| {
                            args.sibling_data.prop("populateBy").is("collection")
                        })
                        .description("This field is auto-populated after-read")
                        .disabled(true)
                        .step(1),
                )
                .label("Populated Docs Total"),
        )
        .interface_name("CarouselBlock")
        .labels(Labels::new("Carousel", "Carousels"))
}
