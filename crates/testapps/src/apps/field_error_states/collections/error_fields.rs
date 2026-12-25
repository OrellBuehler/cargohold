use cargohold::{
    Block, Collection, Error, Field, Labels, Result, ValidateArgs, Validity, array, blocks,
    checkbox, code, collapsible, date, email, group, json, number, point, radio, relationship,
    rich_text, row, select, tab, tabs, text, textarea, unnamed_tab, upload,
};

fn error_fields() -> Vec<Field> {
    vec![
        text("tabText").required().into(),
        collapsible("Collapse me")
            .field(text("text").required())
            .into(),
        array("array")
            .field(text("requiredArrayText").required())
            .field(text("arrayText"))
            .field(
                collapsible("Collapse me")
                    .field(
                        group("group")
                            .field(text("text").required())
                            .field(number("number").required())
                            .field(date("date").required())
                            .field(checkbox("checkbox").required().validate(checkbox_validate)),
                    )
                    .field(
                        row()
                            .field(code("code").required())
                            .field(json("json").required()),
                    )
                    .field(email("email").required())
                    .field(point("point").required())
                    .field(
                        radio("radio", [("mint", "Mint"), ("dark_gray", "Dark Gray")]).required(),
                    )
                    .field(relationship("relationship", "users").required())
                    .field(rich_text("richtext").required())
                    .field(
                        select("select", [("mint", "Mint"), ("dark_gray", "Dark Gray")]).required(),
                    )
                    .field(upload("upload", "uploads").required())
                    .field(text("text").required())
                    .field(textarea("textarea").required()),
            )
            .into(),
    ]
}

// Not ported yet: field-error-states/collections/ErrorFields/index.ts:61
//
// (value) => {
//   if (!value) {
//     return 'This field is required'
//   }
//   return true
// }
fn checkbox_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "field-error-states/collections/ErrorFields/index.ts:61",
    ))
}

pub fn error_fields_collection() -> Collection {
    Collection::new("error-fields")
        .field(
            array("parentArray").field(
                array("childArray")
                    .field(text("childArrayText").required())
                    .min_rows(2)
                    .required(),
            ),
        )
        .field(
            tabs()
                .tab(tab("home").fields(error_fields()).label("Home"))
                .tab(unnamed_tab("Hero").fields(error_fields()))
                .tab(
                    tab("tabWithRequiredArray")
                        .label("Tab with Required Array")
                        .field(
                            array("requiredArray")
                                .required()
                                .field(text("arrayText").required()),
                        ),
                )
                .tab(
                    unnamed_tab("Unnamed Tab with Required Array").field(
                        array("unnamedRequiredArray")
                            .required()
                            .field(text("arrayText").required()),
                    ),
                ),
        )
        .field(blocks("layout").block(block1()))
        .field(
            array("arrayWithMinRows")
                .labels(Labels::new("Min Row", "Min Rows"))
                .min_rows(2)
                .field(text("name"))
                .label("With Min Rows"),
        )
        .field(
            blocks("blocksWithMinRows")
                .labels(Labels::new("Min Rows Block", "Min Rows Blocks"))
                .min_rows(2)
                .block(min_rows_block())
                .label("With Min Rows Blocks"),
        )
        .field(
            group("group")
                .field(text("text").required())
                .label("Group Field"),
        )
        .versions(false)
}

fn block1() -> Block {
    Block::new("block1").fields(error_fields())
}

fn min_rows_block() -> Block {
    Block::new("minRowsBlock")
        .labels(Labels::new("Min Rows Block", "Min Rows Blocks"))
        .field(text("name"))
}
