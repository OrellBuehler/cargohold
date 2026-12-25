use cargohold::{
    Block, Collection, ValidateArgs, Validity, Value, array, blocks, group, json, tab, tabs, text,
};

pub fn validate_matching_text(args: ValidateArgs) -> Validity {
    let expected = [&*args.data, &*args.sibling_data].map(|doc| doc.get("confirmation"));
    matches(&args, &expected, "Translations do not match")
}

fn matches(args: &ValidateArgs, expected: &[Option<&Value>], message: &str) -> Validity {
    let Some(value) = args.value.as_ref().filter(|value| !is_empty(value)) else {
        return Validity::Valid;
    };
    if expected.iter().all(|expected| *expected == Some(value)) {
        Validity::Valid
    } else {
        message.into()
    }
}

fn is_empty(value: &Value) -> bool {
    value.is_null() || value.as_str() == Some("")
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
    let block = args.block_data.as_deref();
    let expected = [Some(&*args.data), block, Some(&*args.sibling_data)]
        .map(|doc| doc.and_then(|doc| doc.get("confirmation")));
    matches(&args, &expected, "Block translations do not match")
}

pub fn json_text_validate(args: ValidateArgs) -> Validity {
    let english = |name: &str| args.data.get(name)?.get("en");
    let shared = english("sharedJSON").and_then(Value::as_str) == Some("shared JSON");
    let expected = english("localizedJSON").filter(|_| shared);
    matches(&args, &[expected], "JSON context does not match")
}

pub fn array_text_validate(args: ValidateArgs) -> Validity {
    let confirmation = args
        .data
        .get("settings")
        .and_then(|settings| settings.get("rows")?.get(0)?.get("confirmation"));
    matches(&args, &[confirmation], "Array context does not match")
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
        .field(text("arrayText").localized().validate(array_text_validate))
        .field(
            tabs()
                .tab(tab("settings").field(array("rows").field(text("confirmation").localized()))),
        )
        .field(blocks("layout").block("locale-validation-block"))
}
