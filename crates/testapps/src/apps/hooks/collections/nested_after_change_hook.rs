use cargohold::{
    Collection, Error, FieldHookArgs, FieldHookOutput, Result, array, group, rich_text, text,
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

// Not ported yet: hooks/collections/NestedAfterChangeHook/index.ts:26
//
// ({ previousValue, operation }) => {
//   if (operation === 'update' && typeof previousValue === 'undefined') {
//     throw new Error('previousValue is missing in nested beforeChange hook')
//   }
// }
fn nested_after_change_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/NestedAfterChangeHook/index.ts:26",
    ))
}
