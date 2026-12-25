use cargohold::{
    Block, Collection, ValidateArgs, Validity, array, blocks, group,
    js::{Js, Prop},
    json, tab, tabs, text,
};

pub fn validate_matching_text(args: ValidateArgs) -> Validity {
    if !args.value.is_truthy()
        || args.value.is(args.data.prop("confirmation"))
            && args.value.is(args.sibling_data.prop("confirmation"))
    {
        Validity::Valid
    } else {
        Validity::from("Translations do not match")
    }
}

pub fn locale_validation_block() -> Block {
    Block::new("locale-validation-block")
        .field(text("confirmation").localized())
        .field(
            group("nested")
                .field(text("confirmation").localized())
                .field(
                    text("matchingText")
                        .localized()
                        .validate(matching_text_validate),
                ),
        )
}

fn matching_text_validate(args: ValidateArgs) -> Validity {
    if !args.value.is_truthy()
        || args.value.is(args.data.prop("confirmation"))
            && args.value.is(args.block_data.prop("confirmation"))
            && args.value.is(args.sibling_data.prop("confirmation"))
    {
        Validity::Valid
    } else {
        Validity::from("Block translations do not match")
    }
}

pub fn json_text_validate(args: ValidateArgs) -> Validity {
    if !args.value.is_truthy()
        || args.value.is(args.data.prop("localizedJSON").prop("en"))
            && args.data.prop("sharedJSON").prop("en").is("shared JSON")
    {
        Validity::Valid
    } else {
        Validity::from("JSON context does not match")
    }
}

pub fn locale_validation() -> Collection {
    Collection::new("locale-validation")
        .field(text("confirmation").localized())
        .field(
            text("matchingText")
                .localized()
                .validate(validate_matching_text),
        )
        .field(json("sharedJSON"))
        .field(json("localizedJSON").localized())
        .field(text("jsonText").localized().validate(json_text_validate))
        .field(
            text("arrayText")
                .localized()
                .validate(|args: ValidateArgs| {
                    if !args.value.is_truthy()
                        || args.value.is(args
                            .data
                            .prop("settings")
                            .prop("rows")
                            .prop(0)
                            .prop("confirmation"))
                    {
                        Validity::Valid
                    } else {
                        Validity::from("Array context does not match")
                    }
                }),
        )
        .field(
            tabs()
                .tab(tab("settings").field(array("rows").field(text("confirmation").localized()))),
        )
        .field(blocks("layout").block("locale-validation-block"))
}
