use cargohold::{Collection, Document, Error, ReadHookArgs, Result, checkbox, text};

pub fn override_access_collection() -> Collection {
    Collection::new("override-access-hooks")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(checkbox("beforeReadCalled"))
        .field(checkbox("beforeReadOverrideAccess"))
        .field(checkbox("afterReadCalled"))
        .field(checkbox("afterReadOverrideAccess"))
        .after_read(override_access_hooks_after_read)
        .before_read(override_access_hooks_before_read)
        .versions(false)
}

// Not ported yet: hooks/collections/OverrideAccess/index.ts:37
//
// ({ context, doc, overrideAccess }) => {
//   return {
//     ...doc,
//     afterReadCalled: true,
//     afterReadOverrideAccess: overrideAccess,
//     beforeReadCalled: context['beforeReadCalled'] as boolean,
//     beforeReadOverrideAccess: context['beforeReadOverrideAccess'] as boolean,
//   }
// }
fn override_access_hooks_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/OverrideAccess/index.ts:37",
    ))
}

// Not ported yet: hooks/collections/OverrideAccess/index.ts:48
//
// ({ context, overrideAccess }) => {
//   context['beforeReadCalled'] = true
//   context['beforeReadOverrideAccess'] = overrideAccess
// }
fn override_access_hooks_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/OverrideAccess/index.ts:48",
    ))
}
