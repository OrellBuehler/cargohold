use cargohold::{
    Block, Collection, CollectionAdmin, FieldAdmin, array, blocks, collapsible, row, text,
};

pub fn row_fields() -> Collection {
    Collection::new("row-fields")
        .admin(CollectionAdmin::new().default_columns(["title", "id"]))
        .field(text("id").label("Custom ID").required())
        .field(row().field(text("title").label("Title within a row").required()))
        .field(
            row()
                .field(
                    text("field_with_width_a")
                        .label("Field with 50% width")
                        .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    text("field_with_width_b")
                        .label("Field with 50% width")
                        .admin(FieldAdmin::new().width("50%")),
                ),
        )
        .field(
            row()
                .field(
                    text("field_with_width_30_percent")
                        .label("Field with 30% width")
                        .admin(FieldAdmin::new().width("30%")),
                )
                .field(
                    text("field_with_width_60_percent")
                        .label("Field with 60% width")
                        .admin(FieldAdmin::new().width("60%")),
                )
                .field(
                    text("field_with_width_20_percent")
                        .label("Field with 20% width")
                        .admin(FieldAdmin::new().width("20%")),
                ),
        )
        .field(
            row()
                .field(
                    collapsible("Collapsible 30% width within a row")
                        .field(text("field_within_collapsible_a").label("Field within collapsible"))
                        .admin(FieldAdmin::new().width("30%")),
                )
                .field(
                    collapsible("Collapsible within a row").field(
                        text("field_within_collapsible_b").label("Field within collapsible"),
                    ),
                ),
        )
        .field(
            row()
                .field(
                    text("field_20_percent_width_within_row_a")
                        .label("Explicit 20% width within a row (A)")
                        .admin(FieldAdmin::new().width("20%")),
                )
                .field(text("no_set_width_within_row_b").label("No set width within a row (B)"))
                .field(text("no_set_width_within_row_c").label("No set width within a row (C)"))
                .field(
                    text("field_20_percent_width_within_row_d")
                        .label("Explicit 20% width within a row (D)")
                        .admin(FieldAdmin::new().width("20%")),
                ),
        )
        .field(
            row()
                .field(
                    blocks("leftColumn")
                        .block(left_text_block())
                        .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    blocks("rightColumn")
                        .block(right_text_block())
                        .admin(FieldAdmin::new().width("50%")),
                ),
        )
        .field(
            row()
                .field(
                    array("arrayLeftColumn")
                        .admin(FieldAdmin::new().width("50%"))
                        .field(text("leftArrayChild")),
                )
                .field(
                    array("arrayRightColumn")
                        .field(text("rightArrayChild"))
                        .admin(FieldAdmin::new().width("50%")),
                ),
        )
}

fn left_text_block() -> Block {
    Block::new("leftTextBlock").field(text("leftText"))
}

fn right_text_block() -> Block {
    Block::new("rightTextBlock").field(text("rightText"))
}
