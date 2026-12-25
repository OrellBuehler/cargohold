use cargohold::{
    Collection, Error, FieldHookArgs, FieldOperation, Result, array, group, rich_text, text,
};

// Not ported yet: lexical: editor (lexicalEditor), hooks/collections/NestedAfterChangeHook/index.ts:41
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
        .field(rich_text("lexical"))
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
