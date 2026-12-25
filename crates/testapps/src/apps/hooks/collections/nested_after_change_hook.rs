use cargohold::{
    Block, Collection, Error, FieldHookArgs, FieldOperation, Result, Value, array, blocks, group,
    js::Js,
    relationship, rich_text,
    richtext::{blocks_feature, lexical, link_feature},
    text,
};

pub fn nested_after_change_hooks() -> Collection {
    Collection::new("nested-after-change-hooks")
        .field(text("text"))
        .field(
            group("group").field(
                array("array").field(
                    text("nestedAfterChange").after_change(nested_after_change_after_change),
                ),
            ),
        )
        .field(rich_text("lexical").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.extend([
                blocks_feature().block(nested_block()).into(),
                link_feature()
                    .fields(|_| vec![blocks("linkBlocks").block(nested_link_block()).into()])
                    .into(),
            ]);
            features
        })))
        .versions(false)
}

fn nested_after_change_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.operation == Some(FieldOperation::Update) && args.previous_value.is_undefined() {
        return Err(
            Error::internal("previousValue is missing in nested beforeChange hook")
                .with_name("Error"),
        );
    }
    Ok(None)
}

fn nested_block() -> Block {
    Block::new("nestedBlock").field(
        text("nestedAfterChange").after_change(nested_block_nested_after_change_after_change),
    )
}

fn nested_block_nested_after_change_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.operation == Some(FieldOperation::Update) && args.previous_value.is_undefined() {
        return Err(
            Error::internal("previousValue is missing in nested beforeChange hook")
                .with_name("Error"),
        );
    }
    Ok(None)
}

fn nested_link_block() -> Block {
    Block::new("nestedLinkBlock").field(
        relationship("nestedRelationship", "relations")
            .after_change(nested_relationship_after_change),
    )
}

fn nested_relationship_after_change(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.operation == Some(FieldOperation::Update) && args.previous_value.is_undefined() {
        return Err(
            Error::internal("previousValue is missing in nested beforeChange hook")
                .with_name("Error"),
        );
    }
    Ok(None)
}
