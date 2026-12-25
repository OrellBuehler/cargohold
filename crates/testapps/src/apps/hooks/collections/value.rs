use cargohold::{Collection, Error, FieldHookArgs, FieldHookOutput, Result, text};

pub fn value_collection() -> Collection {
    Collection::new("value-hooks")
        .field(
            text("slug")
                .before_validate(slug_before_validate)
                .before_change(slug_before_change),
        )
        .field(text("beforeValidate_value"))
        .field(text("beforeChange_value"))
        .versions(false)
}

// Not ported yet: hooks/collections/Value/index.ts:12
//
// ({ value, siblingData }) => {
//   siblingData.beforeValidate_value = String(value)
//   return value
// }
fn slug_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Value/index.ts:12",
    ))
}

// Not ported yet: hooks/collections/Value/index.ts:18
//
// ({ value, siblingData }) => {
//   siblingData.beforeChange_value = String(value)
//   return value
// }
fn slug_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Value/index.ts:18",
    ))
}
