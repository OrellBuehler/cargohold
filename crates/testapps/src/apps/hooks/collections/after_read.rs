use cargohold::{Collection, Document, Error, ReadHookArgs, Result, text};

pub fn after_read_collection() -> Collection {
    Collection::new("after-read")
        .after_read(after_read_after_read)
        .after_read(after_read_after_read_2)
        .field(text("title"))
        .versions(false)
}

// Not ported yet: hooks/collections/AfterRead/index.ts:9
//
// ({ doc }) => {
//   return {
//     ...doc,
//     title: 'afterRead',
//   }
// }
fn after_read_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/AfterRead/index.ts:9",
    ))
}

// Not ported yet: hooks/collections/AfterRead/index.ts:15
//
// () => {
//   return undefined
// }
fn after_read_after_read_2(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/AfterRead/index.ts:15",
    ))
}
