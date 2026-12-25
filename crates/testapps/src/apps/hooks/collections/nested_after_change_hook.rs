use cargohold::{
    Block, Collection, Error, FieldHookArgs, FieldOperation, Result, array, blocks, group,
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
            let block = Block::new("nestedBlock")
                .field(text("nestedAfterChange").after_change(nested_after_change_after_change));
            let link_block = Block::new("nestedLinkBlock").field(
                relationship("nestedRelationship", "relations")
                    .after_change(nested_after_change_after_change),
            );
            let link = link_feature()
                .fields(move |_| vec![blocks("linkBlocks").block(link_block.clone()).into()]);
            let mut features = args.default_features;
            features.extend([blocks_feature().block(block).into(), link.into()]);
            features
        })))
        .versions(false)
}

fn nested_after_change_after_change(args: FieldHookArgs) -> Result<()> {
    if args.operation == Some(FieldOperation::Update) && args.previous_value.is_none() {
        return Err(
            Error::internal("previousValue is missing in nested beforeChange hook")
                .with_name("Error"),
        );
    }
    Ok(())
}
