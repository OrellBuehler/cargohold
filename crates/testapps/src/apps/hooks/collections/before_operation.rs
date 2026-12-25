use cargohold::{
    BeforeOperationArgs, Collection, CollectionVersions, Error, OperationArgs, Result, text,
};

pub fn before_operation_collection() -> Collection {
    Collection::new("beforeOperation")
        .versions(CollectionVersions::new().drafts(true))
        .before_operation(before_operation_before_operation)
        .field(text("category"))
}

// Not ported yet: hooks/collections/BeforeOperation/index.ts:15
//
// ({ operation }) => {
//   // Store operation for testing
//   lastOperation = operation
// }
fn before_operation_before_operation(_: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented(
        "hooks/collections/BeforeOperation/index.ts:15",
    ))
}
