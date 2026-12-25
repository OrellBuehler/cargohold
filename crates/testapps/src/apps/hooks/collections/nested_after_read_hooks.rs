use cargohold::{
    Collection, Error, FieldHookArgs, FieldHookOutput, Result, array, group, relationship, text,
};

pub fn nested_after_read_hooks() -> Collection {
    Collection::new("nested-after-read-hooks")
        .field(text("text"))
        .field(
            group("group")
                .field(
                    array("array")
                        .field(text("input"))
                        .field(text("afterRead").after_read(after_read_after_read))
                        .field(relationship("shouldPopulate", "relations")),
                )
                .field(
                    group("subGroup")
                        .field(
                            text("afterRead")
                                .after_read(nested_after_read_hooks_after_read_after_read),
                        )
                        .field(relationship("shouldPopulate", "relations")),
                ),
        )
        .versions(false)
}

// Not ported yet: hooks/collections/NestedAfterReadHooks/index.ts:33
//
// (): string => {
//   return generatedAfterReadText
// }
fn after_read_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/NestedAfterReadHooks/index.ts:33",
    ))
}

// Not ported yet: hooks/collections/NestedAfterReadHooks/index.ts:55
//
// (): string => {
//   return generatedAfterReadText
// }
fn nested_after_read_hooks_after_read_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/NestedAfterReadHooks/index.ts:55",
    ))
}
