use cargohold::{
    Block, Collection, Error, Result, ValidateArgs, Validity, array, blocks, group, json, tab,
    tabs, text,
};

// Not ported yet: localization/collections/LocaleValidation/index.ts:12
//
// (
//   value,
//   { data, siblingData },
// ) =>
//   !value ||
//   (value === data.confirmation && value === siblingData.confirmation) ||
//   'Translations do not match'
pub fn validate_matching_text(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "localization/collections/LocaleValidation/index.ts:12",
    ))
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

// Not ported yet: localization/collections/LocaleValidation/index.ts:33
//
// (value, { blockData, data, siblingData }) =>
// !value ||
// (value === data.confirmation &&
//   value === blockData.confirmation &&
//   value === siblingData.confirmation) ||
// 'Block translations do not match'
fn matching_text_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "localization/collections/LocaleValidation/index.ts:33",
    ))
}

// Not ported yet: localization/collections/LocaleValidation/index.ts:58
//
// (value, { data }) =>
// !value ||
// (value === data.localizedJSON?.en && data.sharedJSON?.en === 'shared JSON') ||
// 'JSON context does not match'
pub fn json_text_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "localization/collections/LocaleValidation/index.ts:58",
    ))
}

// Not ported yet: localization/collections/LocaleValidation/index.ts:67
//
// (value, { data }) =>
// !value ||
// value === data.settings?.rows?.[0]?.confirmation ||
// 'Array context does not match'
pub fn array_text_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "localization/collections/LocaleValidation/index.ts:67",
    ))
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
