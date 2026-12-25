use cargohold::{
    Block, Collection, Error, FieldHookArgs, FieldHookOutput, Result, array, blocks, group, json,
    text,
};

pub fn duplicate_fields() -> Collection {
    Collection::new("duplicate-fields")
        .field(text("text").required())
        .field(
            text("disabledText")
                .default_value("duplicate-disabled-default")
                .disable_duplicate(),
        )
        .field(
            group("disabledGroup").disable_duplicate().field(
                text("value")
                    .default_value("duplicate-disabled-group-default")
                    .before_duplicate(value_before_duplicate),
            ),
        )
        .field(
            array("disabledArray")
                .default_value(json!([{}]))
                .disable_duplicate()
                .field(text("value").default_value("duplicate-disabled-array-default")),
        )
        .field(
            blocks("disabledBlocks")
                .block(disabled_block())
                .default_value(json!([{ "blockType": "disabledBlock" }]))
                .disable_duplicate(),
        )
        .field(
            array("childDisabledArray").field(text("preserved")).field(
                text("reset")
                    .default_value("duplicate-disabled-child-default")
                    .disable_duplicate(),
            ),
        )
        .field(
            text("disabledLocalizedText")
                .default_value("duplicate-disabled-localized-default")
                .disable_duplicate()
                .localized(),
        )
        .field(
            text("disabledHookText")
                .default_value("duplicate-disabled-hook-default")
                .disable_duplicate()
                .before_duplicate(disabled_hook_text_before_duplicate),
        )
}

// Not ported yet: fields/collections/Duplicate/index.ts:30
//
// ({ req, value }) => {
//   if (req.context.shouldThrowDisabledDuplicateDescendantHook) {
//     throw new Error('disabled descendant hook should not run')
//   }
//
//   return value
// }
fn value_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Duplicate/index.ts:30",
    ))
}

fn disabled_block() -> Block {
    Block::new("disabledBlock")
        .field(text("value").default_value("duplicate-disabled-block-default"))
}

// Not ported yet: fields/collections/Duplicate/index.ts:107
//
// ({ req, value }) => {
//   if (req.context.shouldThrowDisabledDuplicateHook) {
//     throw new Error('disabled hook should not run')
//   }
//
//   return value
// }
fn disabled_hook_text_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Duplicate/index.ts:107",
    ))
}
