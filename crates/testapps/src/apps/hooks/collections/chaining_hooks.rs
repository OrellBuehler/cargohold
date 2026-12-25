use cargohold::{Collection, Document, Error, ReadHookArgs, Result, text};

// Not ported yet: hooks/collections/ChainingHooks/index.ts:5
//
// ({ doc }) => ({
//   ...doc,
//   text: `${doc.text}!`,
// })
fn append_text_hook(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "hooks/collections/ChainingHooks/index.ts:5",
    ))
}

pub fn chaining_hooks() -> Collection {
    Collection::new("chaining-hooks")
        .after_read(append_text_hook)
        .after_read(append_text_hook)
        .field(text("text"))
        .versions(false)
}
