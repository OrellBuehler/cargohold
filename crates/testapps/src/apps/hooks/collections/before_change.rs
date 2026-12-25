use cargohold::{BeforeChangeArgs, Collection, Document, Error, Result, text};

pub fn before_change_hooks() -> Collection {
    Collection::new("before-change-hooks")
        .before_change(before_change_hooks_before_change)
        .field(text("title").label("Title").required())
        .versions(false)
}

// Not ported yet: hooks/collections/BeforeChange/index.ts:7
//
// ({ data }) => {
//   data.title = 'hi from hook'
//
//   return data
// }
fn before_change_hooks_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/BeforeChange/index.ts:7",
    ))
}
