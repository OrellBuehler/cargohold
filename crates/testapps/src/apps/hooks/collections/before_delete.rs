use cargohold::{BeforeDeleteArgs, Collection, Error, Result, text};

pub fn before_delete_collection() -> Collection {
    Collection::new("before-delete-hooks")
        .before_delete(before_delete_hooks_before_delete)
        .field(text("title"))
        .versions(false)
}

// Not ported yet: hooks/collections/BeforeDelete/index.ts:7
//
// ({ id }) => {
//   throw new APIError(`Test error: cannot delete document with ID ${id}`, 401)
// }
fn before_delete_hooks_before_delete(_: BeforeDeleteArgs) -> Result<()> {
    Err(Error::not_implemented(
        "hooks/collections/BeforeDelete/index.ts:7",
    ))
}

pub fn before_delete2_collection() -> Collection {
    Collection::new("before-delete-2-hooks")
        .before_delete(before_delete_2_hooks_before_delete)
        .field(text("title"))
        .versions(false)
}

// Not ported yet: hooks/collections/BeforeDelete/index.ts:25
//
// ({ id }) => {
//   throw new Error(`Test error: cannot delete document with ID ${id}`)
// }
fn before_delete_2_hooks_before_delete(_: BeforeDeleteArgs) -> Result<()> {
    Err(Error::not_implemented(
        "hooks/collections/BeforeDelete/index.ts:25",
    ))
}
