use std::sync::{Mutex, PoisonError};

use cargohold::{BeforeOperationArgs, Collection, CollectionVersions, HookOperation, text};

static LAST_OPERATION: Mutex<Option<HookOperation>> = Mutex::new(None);

pub fn before_operation_collection() -> Collection {
    Collection::new("beforeOperation")
        .versions(CollectionVersions::new().drafts(true))
        .before_operation(before_operation_before_operation)
        .field(text("category"))
}

fn before_operation_before_operation(args: BeforeOperationArgs) {
    *LAST_OPERATION
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(args.operation);
}
