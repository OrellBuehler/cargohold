use cargohold::{
    Block, Collection, Error, FieldHookArgs, Result, Value, array, blocks, group, json, text,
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

fn value_before_duplicate(args: FieldHookArgs) -> Result<Option<Value>> {
    if args
        .req
        .context
        .get("shouldThrowDisabledDuplicateDescendantHook")
        .is_some_and(|value| value == true)
    {
        return Err(Error::internal("disabled descendant hook should not run"));
    }
    Ok(args.value)
}

fn disabled_block() -> Block {
    Block::new("disabledBlock")
        .field(text("value").default_value("duplicate-disabled-block-default"))
}

fn disabled_hook_text_before_duplicate(args: FieldHookArgs) -> Result<Option<Value>> {
    if args
        .req
        .context
        .get("shouldThrowDisabledDuplicateHook")
        .is_some_and(|value| value == true)
    {
        return Err(Error::internal("disabled hook should not run"));
    }
    Ok(args.value)
}
