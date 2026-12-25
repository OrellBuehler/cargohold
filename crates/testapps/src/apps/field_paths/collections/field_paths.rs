use cargohold::{
    Block, Collection, CollectionVersions, Error, FieldHookArgs, FieldHookOutput, Result, array,
    blocks, collapsible, json, row, tab, tabs, text, unnamed_group, unnamed_tab,
};

// Not ported yet: field-paths/collections/FieldPaths/index.ts:31
//
// (args) => attachPathsToDoc(`${fieldIdentifier}_beforeValidate`, args)
fn top_level_named_field_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "field-paths/collections/FieldPaths/index.ts:31",
    ))
}

// Not ported yet: field-paths/collections/FieldPaths/index.ts:32
//
// (args) => attachPathsToDoc(`${fieldIdentifier}_beforeChange`, args)
fn top_level_named_field_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "field-paths/collections/FieldPaths/index.ts:32",
    ))
}

// Not ported yet: field-paths/collections/FieldPaths/index.ts:33
//
// (args) => attachPathsToDoc(`${fieldIdentifier}_afterRead`, args)
fn top_level_named_field_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "field-paths/collections/FieldPaths/index.ts:33",
    ))
}

// Not ported yet: field-paths/collections/FieldPaths/index.ts:34
//
// (args) => attachPathsToDoc(`${fieldIdentifier}_beforeDuplicate`, args)
fn top_level_named_field_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "field-paths/collections/FieldPaths/index.ts:34",
    ))
}

pub fn field_paths() -> Collection {
    Collection::new("field-paths")
        .versions(CollectionVersions::new().drafts(true))
        .field(
            text("topLevelNamedField")
                .before_validate(top_level_named_field_before_validate)
                .before_change(top_level_named_field_before_change)
                .after_read(top_level_named_field_after_read)
                .before_duplicate(top_level_named_field_before_duplicate),
        )
        .field(
            array("array")
                .field(
                    text("fieldWithinArray")
                        .before_validate(top_level_named_field_before_validate)
                        .before_change(top_level_named_field_before_change)
                        .after_read(top_level_named_field_after_read)
                        .before_duplicate(top_level_named_field_before_duplicate),
                )
                .field(
                    array("nestedArray").field(
                        text("fieldWithinNestedArray")
                            .before_validate(top_level_named_field_before_validate)
                            .before_change(top_level_named_field_before_change)
                            .after_read(top_level_named_field_after_read)
                            .before_duplicate(top_level_named_field_before_duplicate),
                    ),
                )
                .field(
                    row().field(
                        text("fieldWithinRowWithinArray")
                            .before_validate(top_level_named_field_before_validate)
                            .before_change(top_level_named_field_before_change)
                            .after_read(top_level_named_field_after_read)
                            .before_duplicate(top_level_named_field_before_duplicate),
                    ),
                ),
        )
        .field(
            row().field(
                text("fieldWithinRow")
                    .before_validate(top_level_named_field_before_validate)
                    .before_change(top_level_named_field_before_change)
                    .after_read(top_level_named_field_after_read)
                    .before_duplicate(top_level_named_field_before_duplicate),
            ),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("Unnamed Tab")
                        .field(
                            text("fieldWithinUnnamedTab")
                                .before_validate(top_level_named_field_before_validate)
                                .before_change(top_level_named_field_before_change)
                                .after_read(top_level_named_field_after_read)
                                .before_duplicate(top_level_named_field_before_duplicate),
                        )
                        .field(
                            tabs().tab(
                                unnamed_tab("Nested Unnamed Tab").field(
                                    text("fieldWithinNestedUnnamedTab")
                                        .before_validate(top_level_named_field_before_validate)
                                        .before_change(top_level_named_field_before_change)
                                        .after_read(top_level_named_field_after_read)
                                        .before_duplicate(top_level_named_field_before_duplicate),
                                ),
                            ),
                        ),
                )
                .tab(
                    tab("namedTab").label("Named Tab").field(
                        text("fieldWithinNamedTab")
                            .before_validate(top_level_named_field_before_validate)
                            .before_change(top_level_named_field_before_change)
                            .after_read(top_level_named_field_after_read)
                            .before_duplicate(top_level_named_field_before_duplicate),
                    ),
                ),
        )
        .field(
            collapsible("Collapsible with Tabs").field(
                tabs()
                    .tab(
                        unnamed_tab("Unnamed Tab Within Collapsible").field(
                            text("fieldWithinUnnamedTabWithinCollapsible")
                                .before_validate(top_level_named_field_before_validate)
                                .before_change(top_level_named_field_before_change)
                                .after_read(top_level_named_field_after_read)
                                .before_duplicate(top_level_named_field_before_duplicate),
                        ),
                    )
                    .tab(
                        tab("namedTabWithinCollapsible")
                            .label("Named Tab Within Collapsible")
                            .field(
                                text("fieldWithinNamedTabWithinCollapsible")
                                    .before_validate(top_level_named_field_before_validate)
                                    .before_change(top_level_named_field_before_change)
                                    .after_read(top_level_named_field_after_read)
                                    .before_duplicate(top_level_named_field_before_duplicate),
                            ),
                    ),
            ),
        )
        .field(
            unnamed_group().label("Unnamed group").field(
                text("textFieldInUnnamedGroup")
                    .before_validate(top_level_named_field_before_validate)
                    .before_change(top_level_named_field_before_change)
                    .after_read(top_level_named_field_after_read)
                    .before_duplicate(top_level_named_field_before_duplicate),
            ),
        )
        .field(blocks("blocks").block(collapsible_block()))
        .field(json("topLevelNamedField_beforeValidate_FieldPaths"))
        .field(json("topLevelNamedField_beforeChange_FieldPaths"))
        .field(json("topLevelNamedField_afterRead_FieldPaths"))
        .field(json("topLevelNamedField_beforeDuplicate_FieldPaths"))
        .field(json("fieldWithinArray_beforeValidate_FieldPaths"))
        .field(json("fieldWithinArray_beforeChange_FieldPaths"))
        .field(json("fieldWithinArray_afterRead_FieldPaths"))
        .field(json("fieldWithinArray_beforeDuplicate_FieldPaths"))
        .field(json("fieldWithinNestedArray_beforeValidate_FieldPaths"))
        .field(json("fieldWithinNestedArray_beforeChange_FieldPaths"))
        .field(json("fieldWithinNestedArray_afterRead_FieldPaths"))
        .field(json("fieldWithinNestedArray_beforeDuplicate_FieldPaths"))
        .field(json("fieldWithinRowWithinArray_beforeValidate_FieldPaths"))
        .field(json("fieldWithinRowWithinArray_beforeChange_FieldPaths"))
        .field(json("fieldWithinRowWithinArray_afterRead_FieldPaths"))
        .field(json("fieldWithinRowWithinArray_beforeDuplicate_FieldPaths"))
        .field(json("fieldWithinRow_beforeValidate_FieldPaths"))
        .field(json("fieldWithinRow_beforeChange_FieldPaths"))
        .field(json("fieldWithinRow_afterRead_FieldPaths"))
        .field(json("fieldWithinRow_beforeDuplicate_FieldPaths"))
        .field(json("fieldWithinUnnamedTab_beforeValidate_FieldPaths"))
        .field(json("fieldWithinUnnamedTab_beforeChange_FieldPaths"))
        .field(json("fieldWithinUnnamedTab_afterRead_FieldPaths"))
        .field(json("fieldWithinUnnamedTab_beforeDuplicate_FieldPaths"))
        .field(json(
            "fieldWithinNestedUnnamedTab_beforeValidate_FieldPaths",
        ))
        .field(json("fieldWithinNestedUnnamedTab_beforeChange_FieldPaths"))
        .field(json("fieldWithinNestedUnnamedTab_afterRead_FieldPaths"))
        .field(json(
            "fieldWithinNestedUnnamedTab_beforeDuplicate_FieldPaths",
        ))
        .field(json("fieldWithinNamedTab_beforeValidate_FieldPaths"))
        .field(json("fieldWithinNamedTab_beforeChange_FieldPaths"))
        .field(json("fieldWithinNamedTab_afterRead_FieldPaths"))
        .field(json("fieldWithinNamedTab_beforeDuplicate_FieldPaths"))
        .field(json(
            "fieldWithinUnnamedTabWithinCollapsible_beforeValidate_FieldPaths",
        ))
        .field(json(
            "fieldWithinUnnamedTabWithinCollapsible_beforeChange_FieldPaths",
        ))
        .field(json(
            "fieldWithinUnnamedTabWithinCollapsible_afterRead_FieldPaths",
        ))
        .field(json(
            "fieldWithinUnnamedTabWithinCollapsible_beforeDuplicate_FieldPaths",
        ))
        .field(json(
            "fieldWithinNamedTabWithinCollapsible_beforeValidate_FieldPaths",
        ))
        .field(json(
            "fieldWithinNamedTabWithinCollapsible_beforeChange_FieldPaths",
        ))
        .field(json(
            "fieldWithinNamedTabWithinCollapsible_afterRead_FieldPaths",
        ))
        .field(json(
            "fieldWithinNamedTabWithinCollapsible_beforeDuplicate_FieldPaths",
        ))
        .field(json("textFieldInUnnamedGroup_beforeValidate_FieldPaths"))
        .field(json("textFieldInUnnamedGroup_beforeChange_FieldPaths"))
        .field(json("textFieldInUnnamedGroup_afterRead_FieldPaths"))
        .field(json("textFieldInUnnamedGroup_beforeDuplicate_FieldPaths"))
        .field(json(
            "textInCollapsibleInCollapsibleBlock_beforeValidate_FieldPaths",
        ))
        .field(json(
            "textInCollapsibleInCollapsibleBlock_beforeChange_FieldPaths",
        ))
        .field(json(
            "textInCollapsibleInCollapsibleBlock_afterRead_FieldPaths",
        ))
        .field(json(
            "textInCollapsibleInCollapsibleBlock_beforeDuplicate_FieldPaths",
        ))
}

fn collapsible_block() -> Block {
    Block::new("CollapsibleBlock").field(
        collapsible("Collapsible").field(
            collapsible("Nested Collapsible").field(
                text("textInCollapsibleInCollapsibleBlock")
                    .before_validate(top_level_named_field_before_validate)
                    .before_change(top_level_named_field_before_change)
                    .after_read(top_level_named_field_after_read)
                    .before_duplicate(top_level_named_field_before_duplicate),
            ),
        ),
    )
}
