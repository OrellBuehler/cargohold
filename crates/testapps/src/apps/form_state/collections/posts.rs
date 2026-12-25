use cargohold::{
    Block, Collection, CollectionAdmin, ConditionArgs, Error, FieldAdmin, FieldComponents,
    FieldHookArgs, FieldHookOutput, Result, SelectFilterOptionsArgs, SelectOption, ValidateArgs,
    Validity, array, blocks, group, number, select, tab, tabs, text, unnamed_tab,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            text("computedTitle")
                .before_change(computed_title_before_change)
                .label("Computed Title"),
        )
        .field(
            text("renderTracker").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("./collections/Posts/RenderTracker.js#RenderTracker".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            text("validateUsingEvent")
                .admin(FieldAdmin::new().description(
                    "This field should only validate on submit. Try typing \"Not allowed\" \
        and submitting the form.",
                ))
                .validate(validate_using_event_validate),
        )
        .field(blocks("blocks").block(text_block()).block(number_block()))
        .field(
            array("array")
                .admin(FieldAdmin::new().components(FieldComponents {
                    row_label: Some("./collections/Posts/ArrayRowLabel.js#ArrayRowLabel".into()),
                    ..FieldComponents::default()
                }))
                .field(
                    text("customTextField")
                        .default_value("This is a default value")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some("./collections/Posts/TextField.js#CustomTextField".into()),
                            ..FieldComponents::default()
                        })),
                )
                .field(text("defaultTextField")),
        )
        .field(
            array("computedArray")
                .admin(FieldAdmin::new().description(
                    "If there is no value, a default row will be added by a beforeChange \
        hook. Otherwise, modifies the rows on save.",
                ))
                .before_change(computed_array_before_change)
                .field(text("text")),
        )
        .field(
            tabs().tab(
                unnamed_tab("Unnamed Tab").field(
                    tabs().tab(
                        tab("namedTab").field(
                            array("arrayInNamedTabInUnnamedTab")
                                .field(text("textInArrayInNamedTabInUnnamedTab")),
                        ),
                    ),
                ),
            ),
        )
        .field(
            select("selectWithAsyncFilterOptions", ["allowed", "excluded"])
                .filter_options(select_with_async_filter_options_filter_options),
        )
        .field(
            blocks("sortedBlocks")
                .block(one())
                .block(two())
                .block(three())
                .before_change(sorted_blocks_before_change),
        )
        .versions(false)
}

// Not ported yet: form-state/collections/Posts/index.ts:19
//
// ({ data }) => data?.title
fn computed_title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "form-state/collections/Posts/index.ts:19",
    ))
}

// Not ported yet: form-state/collections/Posts/index.ts:39
//
// (value, { event }) => {
//   if (event === 'onChange') {
//     return true
//   }
//
//   if (value === 'Not allowed') {
//     return 'This field has been validated only on submit'
//   }
//
//   return true
// }
fn validate_using_event_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "form-state/collections/Posts/index.ts:39",
    ))
}

fn text_block() -> Block {
    Block::new("text").field(text("text"))
}

fn number_block() -> Block {
    Block::new("number").field(number("number"))
}

// Not ported yet: form-state/collections/Posts/index.ts:109
//
// ({ value }) =>
// !value?.length
//   ? [
//       {
//         text: 'This is a computed value.',
//       },
//     ]
//   : value
fn computed_array_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "form-state/collections/Posts/index.ts:109",
    ))
}

// Not ported yet: form-state/collections/Posts/index.ts:159
//
// async ({ options }) => {
//   await Promise.resolve()
//
//   return (options as string[]).filter((option) => option !== 'excluded')
// }
fn select_with_async_filter_options_filter_options(
    _: SelectFilterOptionsArgs,
) -> Result<Vec<SelectOption>> {
    Err(Error::not_implemented(
        "form-state/collections/Posts/index.ts:159",
    ))
}

fn one() -> Block {
    Block::new("one")
        .field(
            text("title").admin(FieldAdmin::new().condition(title_condition).components(
                FieldComponents {
                    field: Some(
                        "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField".into(),
                    ),
                    ..FieldComponents::default()
                },
            )),
        )
        .field(number("order"))
        .field(group("content").field(text("text")))
}

fn two() -> Block {
    Block::new("two")
        .field(
            text("title").admin(FieldAdmin::new().condition(title_condition).components(
                FieldComponents {
                    field: Some(
                        "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField".into(),
                    ),
                    ..FieldComponents::default()
                },
            )),
        )
        .field(number("order"))
        .field(text("content"))
}

fn three() -> Block {
    Block::new("three")
        .field(
            text("title").admin(FieldAdmin::new().condition(title_condition).components(
                FieldComponents {
                    field: Some(
                        "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField".into(),
                    ),
                    ..FieldComponents::default()
                },
            )),
        )
        .field(number("order"))
        .field(text("content"))
}

// Not ported yet: form-state/collections/Posts/index.ts:176
//
// (_, siblingData) => siblingData.order !== -1
fn title_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: form-state/collections/Posts/index.ts:190
//
// ({ value }: { value?: { order: number }[] }) =>
// value?.slice().sort((a, b) => b.order - a.order)
fn sorted_blocks_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "form-state/collections/Posts/index.ts:190",
    ))
}
