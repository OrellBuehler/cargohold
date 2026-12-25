use cargohold::{DefaultValueArgs, Error, Result, Value};

// Not ported yet: storage-azure/client-uploads/collections/MediaWithDocPrefix.ts:14
//
// () => `doc-${Math.random().toString(36).slice(2, 10)}`
pub fn prefix_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "storage-azure/client-uploads/collections/MediaWithDocPrefix.ts:14",
    ))
}
