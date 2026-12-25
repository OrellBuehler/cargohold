use std::cmp::Ordering;

use cargohold::{
    Block, Collection, CollectionAdmin, ConditionArgs, FieldAdmin, FieldComponents, FieldHookArgs,
    SelectFilterOptionsArgs, SelectOption, ValidateArgs, ValidateEvent, Validity, Value, array,
    blocks, group,
    js::{Js, Prop},
    json, number, select, tab, tabs, text, unnamed_tab,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(
            text("computedTitle")
                .before_change(|args: FieldHookArgs| args.data.prop("title").cloned())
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
                .before_change(|args: FieldHookArgs| {
                    if !args.value.length().is_truthy() {
                        Some(json!([{ "text": "This is a computed value." }]))
                    } else {
                        args.value
                    }
                })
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

fn validate_using_event_validate(args: ValidateArgs) -> Validity {
    if args.event == Some(ValidateEvent::Change) {
        return Validity::Valid;
    }
    if args.value.is("Not allowed") {
        return Validity::from("This field has been validated only on submit");
    }
    Validity::Valid
}

fn text_block() -> Block {
    Block::new("text").field(text("text"))
}

fn number_block() -> Block {
    Block::new("number").field(number("number"))
}

fn select_with_async_filter_options_filter_options(
    args: SelectFilterOptionsArgs,
) -> Vec<SelectOption> {
    let options = args.options.into_iter();
    options
        .filter(|option| option.value() != "excluded")
        .collect()
}

fn one() -> Block {
    Block::new("one")
        .field(
            text("title").admin(
                FieldAdmin::new()
                    .condition(|args: ConditionArgs| !args.sibling_data.prop("order").is(-1))
                    .components(FieldComponents {
                        field: Some(
                            "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField"
                                .into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(number("order"))
        .field(group("content").field(text("text")))
}

fn two() -> Block {
    Block::new("two")
        .field(
            text("title").admin(
                FieldAdmin::new()
                    .condition(|args: ConditionArgs| !args.sibling_data.prop("order").is(-1))
                    .components(FieldComponents {
                        field: Some(
                            "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField"
                                .into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(number("order"))
        .field(text("content"))
}

fn three() -> Block {
    Block::new("three")
        .field(
            text("title").admin(
                FieldAdmin::new()
                    .condition(|args: ConditionArgs| !args.sibling_data.prop("order").is(-1))
                    .components(FieldComponents {
                        field: Some(
                            "./collections/Posts/PathBoundTextField/index.js#PathBoundTextField"
                                .into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(number("order"))
        .field(text("content"))
}

fn sorted_blocks_before_change(args: FieldHookArgs) -> Option<Value> {
    let mut blocks = args.value?.as_array()?.clone();
    let order = |block: &Value| block.prop("order").to_number();
    blocks.sort_by(|a, b| order(b).partial_cmp(&order(a)).unwrap_or(Ordering::Equal));
    Some(blocks.into())
}
