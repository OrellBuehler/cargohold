use cargohold::{Error, FieldHookArgs, FieldHookOutput, Result};

// Not ported yet: plugin-nested-docs/collections/populateFullTitle.ts:16
//
// ({ data, originalDoc }) =>
// generateFullTitle(data?.breadcrumbs || originalDoc?.breadcrumbs)
pub fn populate_full_title(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "plugin-nested-docs/collections/populateFullTitle.ts:16",
    ))
}
